//! A screen or window capture for the recording (recording spec, research R7, R9,
//! contracts/record.md `ScreenSession`). For a window, and for a screen on Windows 11 24H2 and later,
//! the app's own Windows Graphics Capture (`crates/platform`, direct link FR-043, research R21; source
//! fixes FR-010) pushes each new picture as it is composed, on the GPU ([`ScreenSession::feed`]):
//!
//! ```text
//! appsrc (memory:D3D11Memory, BGRA, no fixed rate) ! d3d12upload
//!   ! d3d12convert add-borders=true
//!   ! … as below
//! ```
//!
//! The pipeline works on the capture's own Direct3D 11 device ([`FedSource::context`]): with one of
//! its own, `d3d12upload` copies a picture the capture's device may still be writing, and gives a
//! black or an older one (compatibility FR-009, research R1).
//!
//! For a screen before 24H2 (no `MinUpdateInterval`: WGC would give about 60 a second), and for what the
//! app's own capture does not start on, GStreamer's capture:
//!
//! ```text
//! d3d12screencapturesrc capture-api=dxgi (a screen) | wgc (a window, or a screen dxgi failed on)
//!     show-border=false show-cursor=true tonemap=reinhard
//!   ! video/x-raw(memory:D3D12Memory),framerate=<fps>
//!   ! d3d12convert add-borders=true
//!   ! video/x-raw(memory:D3D12Memory),format=NV12,width=<w>,height=<h>,colorimetry=<limited>
//!   ! tee ─ taps
//! ```
//!
//! The frames stay in D3D12 memory, already in the recording's fixed size (black bars keep the
//! aspect, FR-012) and in limited range (research R6): the recording takes them as they are
//! (`record::pipeline::InputMemory::D3d12`). On Linux, the portal's stream (research R9):
//!
//! ```text
//! pipewiresrc fd=<fd> path=<node> always-copy=true
//!   ! videocrop (the part of the picture the stream marks) ! videoconvert ! videoscale add-borders=true
//!   ! video/x-raw,format=NV12,width=<w>,height=<h>,colorimetry=<limited>
//!   ! tee ─ taps
//! ```
//!
//! in system memory, the same size and range (`InputMemory::System`). GNOME gives a window as a picture of the whole
//! screen's size with the window's part marked (`SPA_META_VideoCrop`), which OBS also cuts (compatibility R13, SCR-1). The portal's rate is not
//! forced: a static screen sends frames only when it changes, and the recording's feeder repeats
//! the last one.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gst::prelude::*;
use gst_video::VideoFrameExt;

use crate::frame::{self, Range};
use crate::tap::{Tap, Taps};

/// What a screen session captures (research R7, R9). Handles and casts come from
/// `crates/platform`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenSource {
    /// Windows: a screen by its current `HMONITOR`, through GStreamer's Windows Graphics Capture
    /// (before Windows 11 24H2, when desktop duplication fails to start; about 60 a second).
    Monitor { handle: u64 },
    /// Windows: a screen by its current `HMONITOR`, through DXGI desktop duplication (before
    /// Windows 11 24H2, where Windows Graphics Capture gives at most about 60 a second; later, when
    /// the full-rate capture fails to start).
    Duplication { handle: u64 },
    /// Windows: pictures pushed through a [`Feed`] (the platform's own Windows Graphics Capture,
    /// research R21). Elsewhere the session reports an error (no `d3d12upload`).
    Fed,
    /// Windows: a window by its `HWND`: its client area, or with `title_bar` the whole window
    /// (FR-011a).
    Window { handle: u64, title_bar: bool },
    /// Linux: a portal cast, by its PipeWire remote's fd (the raw descriptor) and its stream's
    /// node (research R9). `pipewiresrc` duplicates the fd at each connection: the caller keeps
    /// the cast (its fd) open for the whole session and closes it after the session. Elsewhere
    /// the session reports an error (no `pipewiresrc`).
    Portal { fd: i32, node: u32 },
}

impl ScreenSource {
    /// An error after frames came means the source went away (`Lost`): a screen that left the
    /// topology, or a portal stream that ended.
    fn lost_on_error(self) -> bool {
        match self {
            ScreenSource::Monitor { .. } | ScreenSource::Duplication { .. } => true,
            ScreenSource::Window { .. } | ScreenSource::Fed => false,
            ScreenSource::Portal { .. } => true,
        }
    }

    fn memory(self) -> Memory {
        match self {
            ScreenSource::Monitor { .. }
            | ScreenSource::Duplication { .. }
            | ScreenSource::Window { .. }
            | ScreenSource::Fed => Memory::D3d12,
            ScreenSource::Portal { .. } => Memory::System,
        }
    }
}

/// Where the session's frames are: D3D12 memory (Windows' capture) or system memory (the
/// portal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Memory {
    D3d12,
    System,
}

/// What a screen session reports, on a GStreamer thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenEvent {
    /// The capture started: the source's own size and rate (before scaling).
    Playing { width: u32, height: u32, fps: u32 },
    /// The window closed (the source ends its stream, probe P3), or the screen left after
    /// frames came (the source errors when its monitor leaves the topology).
    Lost,
    /// The capture failed, with GStreamer's text.
    Error(String),
    /// The capture gives about 60 frames a second at most: desktop duplication does not take this screen and
    /// GStreamer went on with Windows Graphics Capture, or Windows refused a window's full rate ([`Feed::limited`]).
    Limited,
}

type EventSink = dyn Fn(ScreenEvent) + Send + Sync;

/// What starts a fed session's pictures once its pipeline plays; what it returns is kept until
/// the session closes (dropping it stops the pictures).
type Starter = Box<dyn FnOnce(Feed) -> Result<Box<dyn Send>, String> + Send>;

/// A capture ready to feed a session ([`ScreenSession::open_fed`]).
pub struct FedSource {
    context: gst::Context,
    start: Starter,
}

impl FedSource {
    /// `context` holds the Direct3D 11 device the pictures are on (`gst.d3d11.device.handle`), for
    /// the pipeline to use the same one; `start` runs once the pipeline plays, with the [`Feed`] to
    /// push them through, and what it returns is kept until the session closes.
    pub fn new(
        context: gst::Context,
        start: impl FnOnce(Feed) -> Result<Box<dyn Send>, String> + Send + 'static,
    ) -> FedSource {
        FedSource {
            context,
            start: Box::new(start),
        }
    }
}

/// Makes a fed session's capture ready, on the session's worker.
type Prepare = Box<dyn FnOnce() -> Result<FedSource, String> + Send>;

/// A fed session's pushing side.
#[derive(Default)]
struct Fed {
    /// The size of the caps set on the `appsrc`.
    size: Option<(u32, u32)>,
}

/// How the pipeline's source is made.
enum Source {
    Screen(ScreenSource),
    /// Tests: `videotestsrc` as BGRA, as the captures give (uploaded to D3D12 for `D3d12`);
    /// `frames` ends the stream after that many.
    #[cfg(test)]
    Test {
        memory: Memory,
        width: u32,
        height: u32,
        pattern: &'static str,
        frames: Option<u32>,
    },
}

impl Source {
    /// Pictures pushed through a [`Feed`].
    fn fed(&self) -> bool {
        match self {
            Source::Screen(screen) => *screen == ScreenSource::Fed,
            #[cfg(test)]
            Source::Test { .. } => false,
        }
    }

    fn memory(&self) -> Memory {
        match self {
            Source::Screen(screen) => screen.memory(),
            #[cfg(test)]
            Source::Test { memory, .. } => *memory,
        }
    }
}

struct Shared {
    session: u64,
    taps: Arc<Taps>,
    /// Where the frames are, and the scaled size (the view's frames, research R17).
    memory: Memory,
    output: Mutex<(u32, u32)>,
    closed: AtomicBool,
    /// `Lost` or `Error` was sent: nothing more.
    ended: AtomicBool,
    playing: AtomicBool,
    /// A frame went through: an error now means the source left (`Lost`) when `lost_on_error`.
    framed: AtomicBool,
    lost_on_error: bool,
    /// System memory (the portal): a change of the source's size restarts the source element
    /// (see [`restart_source`]).
    restart_on_resize: bool,
    /// The source's last size, from its caps.
    size: Mutex<Option<(u32, u32)>>,
    /// Held while the source restarts: one restart at a time.
    restarting: Mutex<()>,
    /// Restarts done, for the tests.
    restarts: AtomicU64,
    on_event: Box<EventSink>,
    /// A fed session: what keeps its pictures coming.
    feeding: Mutex<Option<Box<dyn Send>>>,
    fed: Mutex<Fed>,
}

impl Shared {
    fn event(&self, event: ScreenEvent) {
        if self.closed.load(Ordering::SeqCst) || self.ended.load(Ordering::SeqCst) {
            return;
        }
        if matches!(event, ScreenEvent::Lost | ScreenEvent::Error(_)) && self.ended.swap(true, Ordering::SeqCst) {
            return;
        }
        (self.on_event)(event);
    }

    /// The source gives pictures of `size` at `fps`: told once.
    fn plays(&self, (width, height): (u32, u32), fps: u32) {
        if !self.playing.swap(true, Ordering::SeqCst) {
            self.event(ScreenEvent::Playing { width, height, fps });
        }
    }
}

/// How long a stream's first picture is waited for before its size is taken from its caps: a still source may
/// give none.
const FIRST_PICTURE: Duration = Duration::from_secs(1);

/// Tells the size of the caps when no picture came to tell its own.
fn playing_soon(shared: &Arc<Shared>, size: (u32, u32), fps: u32) {
    if shared.playing.load(Ordering::SeqCst) {
        return;
    }
    let weak = Arc::downgrade(shared);
    let spawned = std::thread::Builder::new()
        .name(format!("screen-{}-size", shared.session))
        .spawn(move || {
            std::thread::sleep(FIRST_PICTURE);
            if let Some(shared) = weak.upgrade() {
                shared.plays(size, fps);
            }
        });
    if spawned.is_err() {
        shared.plays(size, fps);
    }
}

/// Cuts the part of each picture its `GstVideoCropMeta` marks (`pipewiresrc` adds it from PipeWire's).
struct Cropper {
    /// The `videocrop`.
    element: gst::Element,
    state: Mutex<CropState>,
}

#[derive(Default)]
struct CropState {
    /// The pictures' size and rate, from their caps.
    size: (u32, u32),
    fps: u32,
    /// What is cut at the left, top, right and bottom.
    cut: [u32; 4],
}

impl Cropper {
    fn new(element: gst::Element) -> Self {
        Self {
            element,
            state: Mutex::default(),
        }
    }

    /// Pictures of `size` come: nothing is cut until the first one tells, as the old cut may not fit.
    fn reset(&self, size: (u32, u32), fps: u32) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.size, state.fps) = (size, fps);
        self.cut(&mut state, [0; 4]);
    }

    /// Cuts `buffer`'s marked part from it on; the size and rate it leaves, if the caps came. The mark is taken
    /// off: `videocrop` would add its own cut to it.
    fn follow(&self, buffer: &mut gst::Buffer) -> Option<((u32, u32), u32)> {
        let marked = buffer.meta::<gst_video::VideoCropMeta>().map(|meta| meta.rect());
        if marked.is_some()
            && let Some(meta) = buffer.make_mut().meta_mut::<gst_video::VideoCropMeta>()
        {
            let _ = meta.remove();
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (width, height) = state.size;
        if width == 0 || height == 0 {
            return None;
        }
        let cut = marked.map_or([0; 4], |(x, y, w, h)| {
            let (x, y) = (x.min(width), y.min(height));
            let (w, h) = (w.min(width - x), h.min(height - y));
            match w == 0 || h == 0 {
                true => [0; 4],
                false => [x, y, width - x - w, height - y - h],
            }
        });
        self.cut(&mut state, cut);
        Some(((width - cut[0] - cut[2], height - cut[1] - cut[3]), state.fps))
    }

    fn cut(&self, state: &mut CropState, cut: [u32; 4]) {
        if state.cut == cut {
            return;
        }
        for (side, pixels) in ["left", "top", "right", "bottom"].into_iter().zip(cut) {
            self.element.set_property(side, to_i32(pixels));
        }
        state.cut = cut;
    }
}

/// One screen or window capture, scaled with borders into `width × height` NV12 in D3D12 memory.
/// Closes on [`ScreenSession::close`] or drop.
pub struct ScreenSession {
    shared: Arc<Shared>,
}

impl ScreenSession {
    /// Opens a capture of `source` at `fps` (Windows; the portal's stream keeps its own rate) into
    /// `width × height` (even numbers). Returns at once:
    /// the pipeline is built and set to Playing on a short-lived worker, and the outcome arrives
    /// as events. `session` is the number in the log (and in T043's viewed frames).
    pub fn open(
        source: ScreenSource,
        width: u32,
        height: u32,
        fps: u32,
        session: u64,
        on_event: impl Fn(ScreenEvent) + Send + Sync + 'static,
    ) -> ScreenSession {
        log::info!("session {session}: opening the screen capture {source:?} into {width}x{height}@{fps}");
        let this = Self::new(session, source.lost_on_error(), source.memory(), Box::new(on_event));
        this.start(Source::Screen(source), width, height, fps, None);
        this
    }

    /// Opens a session whose pictures are pushed ([`ScreenSource::Fed`]): `prepare` runs on the
    /// session's worker before the pipeline plays, and what it gives starts the pictures after.
    /// The error of either is the session's `Error`.
    pub fn open_fed(
        width: u32,
        height: u32,
        fps: u32,
        session: u64,
        on_event: impl Fn(ScreenEvent) + Send + Sync + 'static,
        prepare: impl FnOnce() -> Result<FedSource, String> + Send + 'static,
    ) -> ScreenSession {
        log::info!("session {session}: opening a fed screen capture into {width}x{height}");
        let source = ScreenSource::Fed;
        let this = Self::new(session, source.lost_on_error(), source.memory(), Box::new(on_event));
        this.start(Source::Screen(source), width, height, fps, Some(Box::new(prepare)));
        this
    }

    /// The pushing side of a fed session.
    pub fn feed(&self) -> Feed {
        Feed {
            shared: Arc::downgrade(&self.shared),
        }
    }

    fn new(session: u64, lost_on_error: bool, memory: Memory, on_event: Box<EventSink>) -> ScreenSession {
        ScreenSession {
            shared: Arc::new(Shared {
                session,
                taps: Taps::new(session),
                memory,
                output: Mutex::new((0, 0)),
                closed: AtomicBool::new(false),
                ended: AtomicBool::new(false),
                playing: AtomicBool::new(false),
                framed: AtomicBool::new(false),
                lost_on_error,
                restart_on_resize: memory == Memory::System,
                size: Mutex::new(None),
                restarting: Mutex::new(()),
                restarts: AtomicU64::new(0),
                on_event,
                feeding: Mutex::new(None),
                fed: Mutex::new(Fed::default()),
            }),
        }
    }

    fn start(&self, source: Source, width: u32, height: u32, fps: u32, prepare: Option<Prepare>) {
        *self.shared.output.lock().unwrap_or_else(|e| e.into_inner()) = (width, height);
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name(format!("screen-{}-open", shared.session))
            .spawn(move || {
                let started = Instant::now();
                let made = build(&source, width, height, fps, &shared).and_then(|pipeline| {
                    let fed = prepare.map(|prepare| prepare()).transpose()?;
                    Ok((pipeline, fed))
                });
                let (pipeline, fed) = match made {
                    Ok(made) => made,
                    Err(text) => {
                        log::error!("session {}: {text}", shared.session);
                        shared.event(ScreenEvent::Error(text));
                        return;
                    }
                };
                let start = fed.map(|fed| {
                    pipeline.set_context(&fed.context);
                    fed.start
                });
                if !shared.taps.install(&pipeline, || shared.closed.load(Ordering::SeqCst)) {
                    return;
                }
                if let Err(err) = pipeline.set_state(gst::State::Playing) {
                    log::error!("session {}: cannot play: {err}", shared.session);
                    // The bus error, posted before this returns, said why.
                    shared.event(ScreenEvent::Error(err.to_string()));
                }
                if shared.closed.load(Ordering::SeqCst) {
                    let _ = pipeline.set_state(gst::State::Null);
                    return;
                }
                if let Some(start) = start {
                    start_feeding(&shared, start);
                }
                log::info!(
                    "session {}: set to Playing in {} ms",
                    shared.session,
                    started.elapsed().as_millis()
                );
            });
        if let Err(err) = spawned {
            self.shared
                .event(ScreenEvent::Error(format!("cannot start a thread: {err}")));
        }
    }

    /// Adds a branch after the scaling (research R1) whose buffers, NV12 (in D3D12 memory on
    /// Windows, in system memory from the portal), reach `on_buffer` with their capture time on the branch's own streaming thread. Works before the
    /// pipeline exists and while it plays: it then begins with the last frame, the only one while
    /// the screen or window does not change. Removed by dropping the [`Tap`].
    pub fn tap(&self, depth: u32, on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static) -> Tap {
        self.shared
            .taps
            .add_through(depth, &[], true, self.shared.closed.load(Ordering::SeqCst), on_buffer)
    }

    /// Frames for **View in preview** (recording FR-015, research R17): a depth-1 tap whose
    /// buffers, downloaded to system memory on Windows (`d3d12download`), are copied into NV12
    /// [`Frame`](crate::Frame)s in limited range carrying the session number, on the tap's own
    /// thread, so a slow view loses its own frames and never slows the recording's tap. It
    /// begins with the last frame, the only one while the screen or window does not change. Removed
    /// by dropping the [`Tap`].
    pub fn view(&self, on_frame: impl Fn(frame::Frame) + Send + Sync + 'static) -> Tap {
        const DOWNLOAD: &[&str] = &["d3d12download"];
        let through: &'static [&'static str] = match self.shared.memory {
            Memory::D3d12 => DOWNLOAD,
            Memory::System => &[],
        };
        let (width, height) = *self.shared.output.lock().unwrap_or_else(|e| e.into_inner());
        let session = self.shared.session;
        let pool = frame::PlanePool::new();
        self.shared.taps.add_through(
            1,
            through,
            true,
            self.shared.closed.load(Ordering::SeqCst),
            move |buffer, captured| {
                if let Some(frame) = viewed_frame(&buffer, width, height, &pool, captured, session) {
                    on_frame(frame);
                }
            },
        )
    }

    /// The session number.
    pub fn id(&self) -> u64 {
        self.shared.session
    }

    /// Sets the pipeline to Null; idempotent. No event is sent after it.
    pub fn close(&self) {
        if self.shared.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        // The pictures stop first.
        drop(self.shared.feeding.lock().unwrap_or_else(|e| e.into_inner()).take());
        if let Some(pipeline) = self.shared.taps.take() {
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

    #[cfg(test)]
    fn open_test(
        memory: Memory,
        (source_width, source_height): (u32, u32),
        pattern: &'static str,
        frames: Option<u32>,
        (width, height, fps): (u32, u32, u32),
        on_event: impl Fn(ScreenEvent) + Send + Sync + 'static,
    ) -> ScreenSession {
        let this = Self::new(0, false, memory, Box::new(on_event));
        this.start(
            Source::Test {
                memory,
                width: source_width,
                height: source_height,
                pattern,
                frames,
            },
            width,
            height,
            fps,
            None,
        );
        this
    }
}

impl Drop for ScreenSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// Pushes pictures into a fed session ([`ScreenSession::open_fed`]). Pictures before the pipeline
/// plays and after the session closes are dropped.
#[derive(Clone)]
pub struct Feed {
    shared: std::sync::Weak<Shared>,
}

impl Feed {
    /// A new picture, `width × height` B8G8R8A8 in `D3D11Memory` (the platform's capture wraps
    /// its textures so, research R21), composed at `arrived`: stamped with that time on the
    /// pipeline's clock. A new size renegotiates (the bars follow).
    pub fn push(&self, buffer: gst::Buffer, (width, height): (u32, u32), arrived: Instant) {
        let Some(shared) = self.live() else {
            return;
        };
        let mut fed = shared.fed.lock().unwrap_or_else(|e| e.into_inner());
        push_buffer(&shared, &mut fed, buffer, (width, height), arrived);
    }

    /// The pictures come at about 60 a second at most, whatever was asked: the session reports `Limited`.
    pub fn limited(&self) {
        if let Some(shared) = self.live() {
            shared.event(ScreenEvent::Limited);
        }
    }

    /// The source is gone (a closed window, a screen that left): the end of the stream, which the
    /// session reports as `Lost`.
    pub fn end(&self) {
        if let Some(shared) = self.live()
            && let Some(source) = appsrc(&shared)
        {
            let _ = source.end_of_stream();
        }
    }

    fn live(&self) -> Option<Arc<Shared>> {
        self.shared
            .upgrade()
            .filter(|shared| !shared.closed.load(Ordering::SeqCst))
    }
}

/// The caps of a pushed picture: B8G8R8A8 in `D3D11Memory`, square pixels, no fixed rate.
fn fed_caps(width: u32, height: u32) -> gst::Caps {
    gst::Caps::builder("video/x-raw")
        .features(["memory:D3D11Memory"])
        .field("format", "BGRA")
        .field("width", to_i32(width))
        .field("height", to_i32(height))
        .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
        .field("framerate", gst::Fraction::new(0, 1))
        .build()
}

fn appsrc(shared: &Shared) -> Option<gst_app::AppSrc> {
    shared
        .taps
        .pipeline()?
        .by_name("source")?
        .downcast::<gst_app::AppSrc>()
        .ok()
}

/// Pushes `buffer` into the fed session's `appsrc`, stamped with `arrived` on the pipeline's
/// clock; caps of `size` first when the size changed.
fn push_buffer(shared: &Shared, fed: &mut Fed, mut buffer: gst::Buffer, size: (u32, u32), arrived: Instant) {
    let Some(pipeline) = shared.taps.pipeline() else {
        return;
    };
    let (Some(clock), Some(base), Some(source)) = (pipeline.clock(), pipeline.base_time(), appsrc(shared)) else {
        return;
    };
    let age = gst::ClockTime::from_nseconds(u64::try_from(arrived.elapsed().as_nanos()).unwrap_or(u64::MAX));
    let running = clock.time().checked_sub(base).map(|now| now.saturating_sub(age));
    if let Some(buffer) = buffer.get_mut() {
        buffer.set_pts(running);
    }
    if fed.size != Some(size) {
        source.set_caps(Some(&fed_caps(size.0, size.1)));
        fed.size = Some(size);
    }
    let _ = source.push_buffer(buffer);
}

/// A fed session's pipeline plays: its starter runs, and what it returns is kept (dropped at once
/// when the session closed meanwhile).
fn start_feeding(shared: &Arc<Shared>, start: Starter) {
    let feed = Feed {
        shared: Arc::downgrade(shared),
    };
    match start(feed) {
        Ok(feeding) => {
            let mut kept = shared.feeding.lock().unwrap_or_else(|e| e.into_inner());
            if !shared.closed.load(Ordering::SeqCst) {
                *kept = Some(feeding);
            }
        }
        Err(text) => {
            log::error!("session {}: {text}", shared.session);
            shared.event(ScreenEvent::Error(text));
        }
    }
}

fn make(name: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(name)
        .build()
        .map_err(|_| format!("the GStreamer element {name} is missing"))
}

/// `name`, a conversion the processor does, with one thread per core (0; compatibility FR-015).
fn on_every_core(name: &str) -> Result<gst::Element, String> {
    let element = make(name)?;
    element.set_property("n-threads", 0u32);
    Ok(element)
}

fn to_i32(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The capture element for a screen or window (research R7) or a portal cast (research R9).
fn capture(source: ScreenSource) -> Result<gst::Element, String> {
    let (handle, window) = match source {
        ScreenSource::Portal { fd, node } => {
            // `always-copy`: the buffers leave PipeWire's pool at once, so a tap holding frames
            // never starves the stream.
            return gst::ElementFactory::make("pipewiresrc")
                .name("source")
                .property("fd", fd)
                .property("path", node.to_string())
                .property("always-copy", true)
                // The system clock stays the pipeline's: the source restarts on a resize.
                .property("provide-clock", false)
                .build()
                .map_err(|_| "the GStreamer element pipewiresrc is missing".to_string());
        }
        ScreenSource::Fed => {
            return gst::ElementFactory::make("appsrc")
                .name("source")
                .property("is-live", true)
                .property("format", gst::Format::Time)
                // A slow pipeline loses the oldest pictures, never holds the capture's textures.
                .property("max-buffers", 2u64)
                .property_from_str("leaky-type", "downstream")
                .build()
                .map_err(|_| "the GStreamer element appsrc is missing".to_string());
        }
        ScreenSource::Monitor { handle } => (handle, None),
        ScreenSource::Duplication { handle } => (handle, None),
        ScreenSource::Window { handle, title_bar } => (handle, Some(title_bar)),
    };
    let api = if matches!(source, ScreenSource::Duplication { .. }) {
        "dxgi"
    } else {
        "wgc"
    };
    // `capture-api` first: the window properties exist only for WGC.
    let element = gst::ElementFactory::make("d3d12screencapturesrc")
        .name("source")
        .property_from_str("capture-api", api)
        .build()
        .map_err(|_| "the GStreamer element d3d12screencapturesrc is missing".to_string())?;
    element.set_property("show-border", false);
    element.set_property("show-cursor", true);
    // An HDR screen recorded in SDR with normal-looking colors (edge cases).
    crate::set_option(&element, "tonemap", "reinhard");
    match window {
        None => element.set_property("monitor-handle", handle),
        Some(title_bar) => {
            element.set_property("window-handle", handle);
            crate::set_option(
                &element,
                "window-capture-mode",
                if title_bar { "default" } else { "client" },
            );
        }
    }
    Ok(element)
}

/// The scaled frames' caps on Windows: NV12 in D3D12 memory, `width × height`, square pixels (so
/// the conversion adds bars rather than stretching), limited range (research R6).
pub fn output_caps(width: u32, height: u32) -> gst::Caps {
    scaled_caps(Memory::D3d12, width, height)
}

/// A tapped buffer of a session opened at `width × height` as a still image (recording T042: the
/// Linux card's image, the first frame of the portal's stream): NV12 in limited range, its matrix
/// by its height, as [`scaled_caps`] gives it. System memory only (the portal's); None for a
/// buffer that cannot be mapped as such a frame.
pub fn still_of(buffer: &gst::Buffer, width: u32, height: u32) -> Option<crate::Still> {
    let info = gst_video::VideoInfo::builder(gst_video::VideoFormat::Nv12, width, height)
        .build()
        .ok()?;
    let video = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer.as_ref(), &info).ok()?;
    let format = frame::PixelFormat::Nv12;
    let mut planes = Vec::with_capacity(2);
    for (index, (row, rows)) in format.plane_sizes(width, height).into_iter().enumerate() {
        let src = video.plane_data(index as u32).ok()?;
        let stride = usize::try_from(video.plane_stride()[index]).ok()?;
        let mut bytes = Vec::with_capacity(row * rows);
        for y in 0..rows {
            bytes.extend_from_slice(src.get(y * stride..y * stride + row)?);
        }
        planes.push(frame::Plane {
            bytes: bytes.into(),
            stride: row,
        });
    }
    let now = Instant::now();
    let frame = frame::Frame::new(
        width,
        height,
        format,
        planes,
        frame::matrix_for(None, height),
        Range::Limited,
        now,
        now,
        0,
    );
    Some(crate::still(&frame))
}

/// A viewed buffer (system memory, NV12 `width × height` in limited range) copied into a pooled
/// frame, rows packed; None for one that cannot be mapped as such.
fn viewed_frame(
    buffer: &gst::Buffer,
    width: u32,
    height: u32,
    pool: &frame::PlanePool,
    captured: Instant,
    session: u64,
) -> Option<frame::Frame> {
    let info = gst_video::VideoInfo::builder(gst_video::VideoFormat::Nv12, width, height)
        .build()
        .ok()?;
    let video = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer.as_ref(), &info).ok()?;
    let format = frame::PixelFormat::Nv12;
    let mut planes = Vec::with_capacity(2);
    for (index, (row, rows)) in format.plane_sizes(width, height).into_iter().enumerate() {
        let src = video.plane_data(index as u32).ok()?;
        let stride = usize::try_from(video.plane_stride()[index]).ok()?;
        let mut bytes = pool.take(row * rows);
        for (y, dst) in bytes.as_mut_slice().chunks_exact_mut(row).enumerate() {
            dst.copy_from_slice(src.get(y * stride..y * stride + row)?);
        }
        planes.push(frame::Plane { bytes, stride: row });
    }
    Some(frame::Frame::new(
        width,
        height,
        format,
        planes,
        frame::matrix_for(None, height),
        Range::Limited,
        captured,
        Instant::now(),
        session,
    ))
}

/// The scaled frames' caps in `memory`.
fn scaled_caps(memory: Memory, width: u32, height: u32) -> gst::Caps {
    let mut caps = gst::Caps::builder("video/x-raw")
        .field("format", "NV12")
        .field("width", to_i32(width))
        .field("height", to_i32(height))
        .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
        .field("colorimetry", frame::colorimetry(height, Range::Limited).to_string())
        .build();
    if memory == Memory::D3d12
        && let Some(caps) = caps.get_mut()
    {
        caps.set_features(0, Some(gst::CapsFeatures::new(["memory:D3D12Memory"])));
    }
    caps
}

fn build(source: &Source, width: u32, height: u32, fps: u32, shared: &Arc<Shared>) -> Result<gst::Pipeline, String> {
    let pipeline = gst::Pipeline::with_name(&format!("screen-{}", shared.session));
    let memory = source.memory();
    let mut chain: Vec<gst::Element> = match source {
        Source::Screen(ScreenSource::Fed) => vec![capture(ScreenSource::Fed)?, make("d3d12upload")?],
        Source::Screen(screen) => vec![capture(*screen)?],
        #[cfg(test)]
        Source::Test {
            width,
            height,
            pattern,
            frames,
            ..
        } => {
            let test = gst::ElementFactory::make("videotestsrc")
                .name("source")
                .property("is-live", true)
                .property_from_str("pattern", pattern)
                .property("num-buffers", frames.map_or(-1, to_i32))
                .build()
                .map_err(|e| e.to_string())?;
            let caps = gst::ElementFactory::make("capsfilter")
                .name("test-size")
                .build()
                .map_err(|e| e.to_string())?;
            caps.set_property(
                "caps",
                gst::Caps::builder("video/x-raw")
                    .field("format", "BGRA")
                    .field("width", to_i32(*width))
                    .field("height", to_i32(*height))
                    .build(),
            );
            match memory {
                Memory::D3d12 => vec![test, caps, make("d3d12upload")?],
                Memory::System => vec![test, caps],
            }
        }
    };
    // The first element after the source: its sink pad sees the source's own caps.
    let first = chain.len();
    let mut cropper = None;
    match memory {
        Memory::D3d12 => {
            // Pushed pictures keep their own times: the feeders downstream drop or repeat them
            // into their fixed rate.
            if !source.fed() {
                let rate = make("capsfilter")?;
                rate.set_property(
                    "caps",
                    gst::Caps::builder("video/x-raw")
                        .features(["memory:D3D12Memory"])
                        .field("framerate", gst::Fraction::new(to_i32(fps.max(1)), 1))
                        .build(),
                );
                chain.push(rate);
            }
            let convert = make("d3d12convert")?;
            convert.set_property("add-borders", true);
            chain.push(convert);
        }
        Memory::System => {
            // Square pixels: `pipewiresrc` offers any pixel aspect and settles on the lowest
            // (1:2147483647), which `videoscale` would stretch instead of adding bars.
            let square = make("capsfilter")?;
            square.set_property(
                "caps",
                gst::Caps::builder("video/x-raw")
                    .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
                    .build(),
            );
            let crop = make("videocrop")?;
            let convert = on_every_core("videoconvert")?;
            let scale = on_every_core("videoscale")?;
            scale.set_property("add-borders", true);
            cropper = Some(crop.clone());
            chain.extend([square, crop, convert, scale]);
        }
    }
    let first = chain[first].clone();
    let scaled = make("capsfilter")?;
    scaled.set_property("caps", scaled_caps(memory, width, height));
    let tee = gst::ElementFactory::make("tee")
        .name("tee")
        .property("allow-not-linked", true)
        .build()
        .map_err(|_| "the GStreamer element tee is missing".to_string())?;
    chain.extend([scaled, tee.clone()]);
    pipeline.add_many(&chain).map_err(|e| format!("pipeline: {e}"))?;
    gst::Element::link_many(&chain).map_err(|e| format!("pipeline: {e}"))?;

    let cropper = cropper.map(|element| Arc::new(Cropper::new(element)));
    let cropped = cropper.clone();
    // Playing: the source's first caps, its own size and rate.
    if let Some(pad) = first.static_pad("sink") {
        let weak = Arc::downgrade(shared);
        pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
            if let Some(gst::PadProbeData::Event(event)) = &info.data
                && let gst::EventView::Caps(caps) = event.view()
                && let Some(shared) = weak.upgrade()
                && let Ok(video) = gst_video::VideoInfo::from_caps(caps.caps())
            {
                log::info!(
                    "session {}: source {}x{} {} {}/{} pixel aspect {}:{}",
                    shared.session,
                    video.width(),
                    video.height(),
                    video.format().to_str(),
                    video.fps().numer(),
                    video.fps().denom(),
                    video.par().numer(),
                    video.par().denom()
                );
                let size = (video.width(), video.height());
                let fps = caps.caps().structure(0).map_or(fps, |s| source_fps(s, fps));
                match &cropper {
                    // The first picture says which part of it is the source's.
                    Some(cropper) => {
                        cropper.reset(size, fps);
                        playing_soon(&shared, size, fps);
                    }
                    None => shared.plays(size, fps),
                }
                let previous = shared.size.lock().ok().and_then(|mut last| last.replace(size));
                if shared.restart_on_resize && previous.is_some_and(|previous| previous != size) {
                    restart_source(&shared);
                }
            }
            gst::PadProbeReturn::Ok
        });
    }
    if let Some(pad) = first.static_pad("sink")
        && let Some(cropper) = cropped
    {
        let weak = Arc::downgrade(shared);
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(gst::PadProbeData::Buffer(buffer)) = &mut info.data
                && let Some((size, fps)) = cropper.follow(buffer)
                && let Some(shared) = weak.upgrade()
            {
                shared.plays(size, fps);
            }
            gst::PadProbeReturn::Ok
        });
    }
    if matches!(source, Source::Screen(ScreenSource::Duplication { .. }))
        && let Some(element) = pipeline.by_name("source")
    {
        let weak = Arc::downgrade(shared);
        element.connect_notify(Some("capture-api"), move |element, _| {
            let api = element.property_value("capture-api");
            if gst::glib::EnumValue::from_value(&api).is_some_and(|(_, api)| api.nick() == "wgc")
                && let Some(shared) = weak.upgrade()
            {
                log::warn!(
                    "session {}: no desktop duplication, on Windows Graphics Capture",
                    shared.session
                );
                shared.event(ScreenEvent::Limited);
            }
        });
    }
    // The first frame, and the end of stream: a closed window (probe P3).
    if let Some(pad) = tee.static_pad("sink") {
        let weak = Arc::downgrade(shared);
        pad.add_probe(
            gst::PadProbeType::BUFFER | gst::PadProbeType::EVENT_DOWNSTREAM,
            move |_, info| {
                let Some(shared) = weak.upgrade() else {
                    return gst::PadProbeReturn::Remove;
                };
                match &info.data {
                    Some(gst::PadProbeData::Buffer(buffer)) => {
                        shared.taps.keep(buffer);
                        if !shared.framed.swap(true, Ordering::SeqCst) {
                            log::info!("session {}: first frame", shared.session);
                        }
                    }
                    Some(gst::PadProbeData::Event(event)) if event.type_() == gst::EventType::Eos => {
                        log::info!("session {}: end of stream", shared.session);
                        shared.event(ScreenEvent::Lost);
                    }
                    _ => {}
                }
                gst::PadProbeReturn::Ok
            },
        );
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

/// Restarts the source element (Null, then the pipeline's state) on a worker thread, as the
/// caps come on its streaming thread. `pipewiresrc` (PipeWire 1.6.10) delivers frames once every
/// few seconds after the stream renegotiates a new size (a window resized; KWin queues the frames
/// on time, the element dequeues them late, research R9); a new connection negotiates the new size
/// from the start and streams normally. The fd is duplicated again: the cast keeps it open.
fn restart_source(shared: &Arc<Shared>) {
    let session = shared.session;
    let shared = Arc::clone(shared);
    let spawned = std::thread::Builder::new()
        .name(format!("screen-{session}-restart"))
        .spawn(move || {
            let Ok(_one) = shared.restarting.lock() else {
                return;
            };
            if shared.closed.load(Ordering::SeqCst) {
                return;
            }
            let Some(source) = shared.taps.pipeline().and_then(|p| p.by_name("source")) else {
                return;
            };
            let started = Instant::now();
            if let Err(err) = source.set_state(gst::State::Null) {
                log::warn!("session {}: cannot stop the source: {err}", shared.session);
            }
            if let Err(err) = source.sync_state_with_parent() {
                log::warn!("session {}: cannot restart the source: {err}", shared.session);
            }
            shared.restarts.fetch_add(1, Ordering::SeqCst);
            log::info!(
                "session {}: source restarted for its new size in {} ms",
                shared.session,
                started.elapsed().as_millis()
            );
        });
    if let Err(err) = spawned {
        log::warn!("session {session}: cannot restart the source: {err}");
    }
}

/// The source's rate in whole frames per second: its `framerate`, else its `max-framerate` (a
/// PipeWire stream's variable rate is `0/1` with a maximum), else `fallback`.
fn source_fps(caps: &gst::StructureRef, fallback: u32) -> u32 {
    let whole = |rate: gst::Fraction| {
        (rate.numer() > 0 && rate.denom() > 0)
            .then(|| (f64::from(rate.numer()) / f64::from(rate.denom())).round() as u32)
    };
    ["framerate", "max-framerate"]
        .into_iter()
        .find_map(|field| caps.get::<gst::Fraction>(field).ok().and_then(whole))
        .unwrap_or(fallback)
}

/// Logs every error and warning; the first error ends the session: a screen or a portal stream
/// that gave frames has left (`Lost`, research R7, R9), anything else is an `Error`.
fn on_message(shared: &Shared, message: &gst::Message) {
    match message.view() {
        gst::MessageView::Error(err) => {
            log::error!(
                "session {}: {} ({}) from {:?}",
                shared.session,
                err.error(),
                err.debug().map(|d| d.to_string()).unwrap_or_default(),
                err.src().map(|s| s.path_string())
            );
            if shared.lost_on_error && shared.framed.load(Ordering::SeqCst) {
                shared.event(ScreenEvent::Lost);
            } else {
                shared.event(ScreenEvent::Error(err.error().to_string()));
            }
        }
        gst::MessageView::Warning(warning) => log::warn!(
            "session {}: {} ({})",
            shared.session,
            warning.error(),
            warning.debug().map(|d| d.to_string()).unwrap_or_default()
        ),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;
    use std::sync::mpsc;

    const WAIT: Duration = Duration::from_secs(10);

    #[test]
    fn the_processor_s_conversions_use_every_core() {
        gst::init().unwrap();
        for name in ["videoconvert", "videoscale"] {
            let element = on_every_core(name).unwrap();
            assert_eq!(element.property::<u32>("n-threads"), 0, "{name}");
        }
    }

    fn events() -> (
        impl Fn(ScreenEvent) + Send + Sync + 'static,
        mpsc::Receiver<ScreenEvent>,
    ) {
        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        (
            move |event| {
                let _ = sender.lock().unwrap().send(event);
            },
            receiver,
        )
    }

    /// The luma of row `y` of an NV12 buffer (in D3D12 memory, mapped through a staging copy).
    /// Without a video meta the planes are GStreamer's default layout: the luma first, its
    /// stride the width rounded up to 4.
    fn luma_row(buffer: &gst::Buffer, y: usize, width: usize) -> Vec<u8> {
        let (offset, stride) = buffer
            .meta::<gst_video::VideoMeta>()
            .map_or((0, width.next_multiple_of(4)), |meta| {
                (meta.offset()[0], meta.stride()[0] as usize)
            });
        let map = buffer.map_readable().unwrap();
        let start = offset + y * stride;
        map[start..start + width].to_vec()
    }

    /// The memories whose elements exist: system memory everywhere, D3D12 on Windows.
    fn memories() -> Vec<Memory> {
        gst::init().unwrap();
        let mut memories = vec![Memory::System];
        if gst::ElementFactory::find("d3d12upload").is_some() {
            memories.push(Memory::D3d12);
        }
        memories
    }

    #[test]
    fn a_picture_is_scaled_with_bars_into_limited_nv12() {
        for memory in memories() {
            let (on_event, events) = events();
            // 4:3 white into 16:9: bars of 160 pixels on each side.
            let session = ScreenSession::open_test(memory, (640, 480), "white", None, (1280, 720, 30), on_event);
            let (sender, buffers) = mpsc::sync_channel(4);
            let _tap = session.tap(2, move |buffer, _| {
                let _ = sender.try_send(buffer);
            });
            // The test source's own rate: 30/1.
            assert_eq!(
                events.recv_timeout(WAIT).unwrap(),
                ScreenEvent::Playing {
                    width: 640,
                    height: 480,
                    fps: 30
                },
                "{memory:?}"
            );
            let buffer = buffers.recv_timeout(WAIT).unwrap();
            let row = luma_row(&buffer, 360, 1280);
            for x in [0, 80, 150, 1130, 1200, 1279] {
                assert!((15..=17).contains(&row[x]), "{memory:?}: bar at {x}: {}", row[x]);
            }
            for x in [170, 640, 1110] {
                assert!((234..=236).contains(&row[x]), "{memory:?}: picture at {x}: {}", row[x]);
            }
            session.close();
        }
    }

    #[test]
    fn the_view_gives_nv12_frames_in_system_memory_beside_the_recording_tap() {
        for memory in memories() {
            let (on_event, events) = events();
            // 4:3 white into 16:9: bars of 160 pixels on each side.
            let session = ScreenSession::open_test(memory, (640, 480), "white", None, (1280, 720, 30), on_event);
            let (sender, buffers) = mpsc::sync_channel(4);
            let _tap = session.tap(2, move |buffer, _| {
                let _ = sender.try_send(buffer);
            });
            assert!(matches!(
                events.recv_timeout(WAIT).unwrap(),
                ScreenEvent::Playing { .. }
            ));
            buffers.recv_timeout(WAIT).unwrap();
            // Added while it plays, as View in preview is.
            let (sender, frames) = mpsc::sync_channel(1);
            let view = session.view(move |frame| {
                let _ = sender.try_send(frame);
            });
            let frame = frames.recv_timeout(WAIT).unwrap();
            assert_eq!(
                (
                    frame.width,
                    frame.height,
                    frame.format,
                    frame.range,
                    frame.matrix,
                    frame.session
                ),
                (
                    1280,
                    720,
                    frame::PixelFormat::Nv12,
                    Range::Limited,
                    frame::Matrix::Bt709,
                    0
                ),
                "{memory:?}"
            );
            let luma = &frame.planes()[0];
            assert_eq!(luma.stride, 1280, "{memory:?}");
            let row = &luma.bytes.as_slice()[360 * 1280..361 * 1280];
            for x in [0, 80, 1200, 1279] {
                assert!((15..=17).contains(&row[x]), "{memory:?}: bar at {x}: {}", row[x]);
            }
            for x in [170, 640, 1110] {
                assert!((234..=236).contains(&row[x]), "{memory:?}: picture at {x}: {}", row[x]);
            }
            // Removing the view leaves the recording's tap flowing.
            drop(view);
            while buffers.try_recv().is_ok() {}
            buffers.recv_timeout(WAIT).unwrap();
            session.close();
        }
    }

    #[test]
    fn a_system_memory_buffer_turns_into_a_still_with_its_bars() {
        gst::init().unwrap();
        let (on_event, events) = events();
        // 4:3 white into 16:9 at the card's size: bars of 60 pixels on each side.
        let session = ScreenSession::open_test(Memory::System, (640, 480), "white", None, (480, 270, 30), on_event);
        let (sender, buffers) = mpsc::sync_channel(1);
        let _tap = session.tap(1, move |buffer, _| {
            let _ = sender.try_send(buffer);
        });
        assert!(matches!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Playing { .. }
        ));
        let still = still_of(&buffers.recv_timeout(WAIT).unwrap(), 480, 270).unwrap();
        assert_eq!((still.width, still.height, still.rgb.len()), (480, 270, 480 * 270 * 3));
        let pixel = |x: usize| &still.rgb[(135 * 480 + x) * 3..(135 * 480 + x) * 3 + 3];
        for x in [0, 30, 450, 479] {
            assert!(pixel(x).iter().all(|&c| c <= 2), "bar at {x}: {:?}", pixel(x));
        }
        for x in [70, 240, 410] {
            assert!(pixel(x).iter().all(|&c| c >= 253), "picture at {x}: {:?}", pixel(x));
        }
        // Too small a frame for the buffer's size is refused, not read past its end.
        assert!(still_of(&gst::Buffer::with_size(16).unwrap(), 480, 270).is_none());
        session.close();
    }

    #[test]
    fn a_source_that_changes_size_keeps_the_size_with_new_bars() {
        for memory in memories() {
            let (on_event, events) = events();
            // A window resized from wide (16:9) to tall (3:4).
            let session = ScreenSession::open_test(memory, (640, 360), "white", None, (1280, 720, 30), on_event);
            let (sender, buffers) = mpsc::sync_channel(1);
            let _tap = session.tap(1, move |buffer, _| {
                let _ = sender.try_send(buffer);
            });
            assert!(matches!(
                events.recv_timeout(WAIT).unwrap(),
                ScreenEvent::Playing { .. }
            ));
            let wide = luma_row(&buffers.recv_timeout(WAIT).unwrap(), 360, 1280);
            assert!(
                (234..=236).contains(&wide[5]),
                "{memory:?}: no bars when wide: {}",
                wide[5]
            );
            let size = session.shared.taps.pipeline().unwrap().by_name("test-size").unwrap();
            size.set_property(
                "caps",
                gst::Caps::builder("video/x-raw")
                    .field("format", "BGRA")
                    .field("width", 480)
                    .field("height", 640)
                    .build(),
            );
            // 3:4 into 1280 × 720: 540 wide, bars of 370.
            let deadline = std::time::Instant::now() + WAIT;
            let tall = loop {
                let buffer = buffers.recv_timeout(WAIT).unwrap();
                let size = buffer
                    .meta::<gst_video::VideoMeta>()
                    .map_or(buffer.size(), |meta| (meta.width() * meta.height()) as usize * 3 / 2);
                assert_eq!(size, 1280 * 720 * 3 / 2, "{memory:?}");
                let row = luma_row(&buffer, 360, 1280);
                if row[5] < 100 || std::time::Instant::now() > deadline {
                    break row;
                }
            };
            for x in [5, 360, 920, 1275] {
                assert!((15..=17).contains(&tall[x]), "{memory:?}: bar at {x}: {}", tall[x]);
            }
            for x in [380, 640, 900] {
                assert!(
                    (234..=236).contains(&tall[x]),
                    "{memory:?}: picture at {x}: {}",
                    tall[x]
                );
            }
            // The portal's path restarts its source once for the new size, and frames keep
            // coming after it; Windows' does not restart.
            let restarted = memory == Memory::System;
            let deadline = std::time::Instant::now() + WAIT;
            while restarted
                && session.shared.restarts.load(Ordering::SeqCst) == 0
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            for _ in 0..5 {
                buffers.recv_timeout(WAIT).unwrap();
            }
            assert_eq!(
                session.shared.restarts.load(Ordering::SeqCst),
                u64::from(restarted),
                "{memory:?}"
            );
            session.close();
        }
    }

    #[test]
    fn a_marked_part_is_cut_and_keeps_its_shape() {
        gst::init().unwrap();
        let (on_event, events) = events();
        // GNOME's window stream: a picture of the screen's size, the window's part marked.
        let session = ScreenSession::open_test(Memory::System, (1920, 1080), "white", None, (640, 360, 30), on_event);
        let part = Arc::new(Mutex::new((0u32, 0u32, 960u32, 540u32)));
        let deadline = Instant::now() + WAIT;
        let source = loop {
            let pipeline = session.shared.taps.pipeline();
            if let Some(source) = pipeline.and_then(|p| p.by_name("test-size")) {
                break source;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        };
        let marked = Arc::clone(&part);
        source
            .static_pad("src")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                if let Some(gst::PadProbeData::Buffer(buffer)) = &mut info.data {
                    let part = *marked.lock().unwrap();
                    let buffer = buffer.make_mut();
                    gst_video::VideoCropMeta::add(buffer, part);
                    // Outside the part, black: it must not show.
                    let (x, y, w, h) = part;
                    let mut map = buffer.map_writable().unwrap();
                    for (i, pixel) in map.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let (px, py) = (i as u32 % 1920, i as u32 / 1920);
                        if px < x || px >= x + w || py < y || py >= y + h {
                            pixel.fill(0);
                        }
                    }
                }
                gst::PadProbeReturn::Ok
            });
        let (sender, buffers) = mpsc::sync_channel(1);
        let _tap = session.tap(1, move |buffer, _| {
            let _ = sender.try_send(buffer);
        });
        let ScreenEvent::Playing { width, height, .. } = events.recv_timeout(WAIT).unwrap() else {
            panic!("not playing");
        };
        // The probe may come after the first pictures, which are then whole.
        assert!(
            [(960, 540), (1920, 1080)].contains(&(width, height)),
            "{width}x{height}"
        );
        let until = |wanted: &dyn Fn(&[u8]) -> bool, y: usize| {
            let deadline = Instant::now() + WAIT;
            loop {
                let row = luma_row(&buffers.recv_timeout(WAIT).unwrap(), y, 640);
                if wanted(&row) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "{:?}",
                    [row[5], row[200], row[320], row[635]]
                );
            }
        };
        let white = |luma: u8| luma > 230;
        let black = |luma: u8| luma < 20;
        until(&|row| [5, 320, 635].iter().all(|&x| white(row[x])), 355);
        // The window gets tall, elsewhere in the picture: 3:4 into 640 × 360 is 270 wide.
        *part.lock().unwrap() = (300, 200, 600, 800);
        until(
            &|row| [5, 175, 465, 635].iter().all(|&x| black(row[x])) && [195, 320, 445].iter().all(|&x| white(row[x])),
            5,
        );
        assert_eq!(
            session.shared.restarts.load(Ordering::SeqCst),
            0,
            "the picture's size is the same"
        );
        session.close();
    }

    #[test]
    fn the_end_of_the_stream_is_lost() {
        for memory in memories() {
            let (on_event, events) = events();
            let session = ScreenSession::open_test(memory, (320, 240), "ball", Some(10), (320, 180, 30), on_event);
            let _tap = session.tap(2, |_, _| {});
            assert!(matches!(
                events.recv_timeout(WAIT).unwrap(),
                ScreenEvent::Playing { .. }
            ));
            assert_eq!(events.recv_timeout(WAIT).unwrap(), ScreenEvent::Lost, "{memory:?}");
            session.close();
        }
    }

    #[test]
    fn nothing_is_reported_after_close() {
        for memory in memories() {
            let (on_event, events) = events();
            let session = ScreenSession::open_test(memory, (320, 240), "ball", Some(30), (320, 180, 30), on_event);
            assert!(matches!(
                events.recv_timeout(WAIT).unwrap(),
                ScreenEvent::Playing { .. }
            ));
            session.close();
            assert!(events.recv_timeout(Duration::from_millis(1500)).is_err(), "{memory:?}");
        }
    }

    #[test]
    fn a_portal_cast_without_pipewiresrc_is_an_error() {
        gst::init().unwrap();
        if gst::ElementFactory::find("pipewiresrc").is_some() {
            return;
        }
        let (on_event, events) = events();
        let session = ScreenSession::open(ScreenSource::Portal { fd: -1, node: 0 }, 320, 180, 30, 0, on_event);
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Error("the GStreamer element pipewiresrc is missing".into())
        );
        assert!(events.recv_timeout(Duration::from_millis(300)).is_err());
        session.close();
    }

    #[test]
    fn the_source_rate_is_its_frame_rate_else_its_maximum() {
        gst::init().unwrap();
        let caps = |text: &str| gst::Caps::from_str(text).unwrap();
        let fps = |text: &str| source_fps(caps(text).structure(0).unwrap(), 60);
        assert_eq!(fps("video/x-raw,framerate=144/1"), 144);
        assert_eq!(fps("video/x-raw,framerate=60000/1001"), 60);
        // A PipeWire screen cast: a variable rate with a maximum.
        assert_eq!(fps("video/x-raw,framerate=0/1,max-framerate=60/1"), 60);
        assert_eq!(fps("video/x-raw,framerate=0/1,max-framerate=120/1"), 120);
        assert_eq!(fps("video/x-raw,framerate=0/1"), 60);
        assert_eq!(fps("video/x-raw"), 60);
    }

    /// Test pictures on the graphics card, and the context of the Direct3D 11 device they are on.
    struct Pictures {
        sink: gst_app::AppSink,
        context: gst::Context,
    }

    /// Pictures in `D3D11Memory` as the platform's capture gives them (B8G8R8A8), made by
    /// GStreamer from a test pattern on the device of `context`, else on one of their own; None
    /// without a graphics card.
    fn d3d11_pictures(width: u32, height: u32, pattern: &str, context: Option<&gst::Context>) -> Option<Pictures> {
        card_pictures(-1, width, height, pattern, context)
    }

    /// [`d3d11_pictures`] on the graphics card numbered `card` in Windows' list, -1 for the default
    /// one or the context's; None when there is no such card.
    fn card_pictures(
        card: i32,
        width: u32,
        height: u32,
        pattern: &str,
        context: Option<&gst::Context>,
    ) -> Option<Pictures> {
        const DEVICE: &str = "gst.d3d11.device.handle";
        gst::init().unwrap();
        gst::ElementFactory::find("d3d11upload")?;
        // The memory asked for by name: else `d3d11upload` passes the pattern's system memory on.
        let pipeline = gst::parse::launch(&format!(
            "videotestsrc pattern={pattern} ! video/x-raw,format=BGRA,width={width},height={height} \
             ! d3d11upload adapter={card} ! video/x-raw(memory:D3D11Memory) \
             ! appsink name=out max-buffers=4 drop=true sync=false"
        ))
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
        if let Some(context) = context {
            pipeline.set_context(context);
        }
        let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
        pipeline.set_state(gst::State::Playing).ok()?;
        let first = sink.pull_sample().ok()?;
        assert!(first.buffer().unwrap().peek_memory(0).is_type("D3D11Memory"));
        let context = pipeline.context(DEVICE).expect("the upload tells its device");
        let device = context.structure().get::<gst::Object>("device").unwrap();
        // The sink keeps the pipeline: dropped with it.
        unsafe { sink.set_data("pipeline", pipeline) };
        // Windows' software renderer is not a graphics card.
        device
            .property::<bool>("hardware")
            .then_some(Pictures { sink, context })
    }

    /// A fed session pushing pictures of each size in turn from its own thread: a size until `next`
    /// is set (a count would run out before a busy PC's pipeline takes the first picture), the last
    /// one until closed or, with `end`, that many before ending the feed. `stopped` is set when the
    /// session drops what the starter returned.
    fn fed_session(
        sizes: Vec<(u32, u32)>,
        next: Arc<AtomicBool>,
        end: Option<usize>,
        out: (u32, u32),
        on_event: impl Fn(ScreenEvent) + Send + Sync + 'static,
        stopped: Arc<AtomicBool>,
    ) -> Option<ScreenSession> {
        // One device for every size, as a capture has.
        let mut context = None;
        let mut sinks = Vec::new();
        for (width, height) in sizes {
            let pictures = d3d11_pictures(width, height, "white", context.as_ref())?;
            context.get_or_insert(pictures.context);
            sinks.push((pictures.sink, (width, height)));
        }
        struct Guard(Arc<AtomicBool>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let start = move |feed: Feed| {
            let guard = Guard(Arc::clone(&stopped));
            std::thread::spawn(move || {
                let last = sinks.len() - 1;
                for (index, (sink, size)) in sinks.iter().enumerate() {
                    let count = end.filter(|_| index == last).unwrap_or(usize::MAX);
                    for _ in 0..count {
                        if stopped.load(Ordering::SeqCst) {
                            return;
                        }
                        if index != last && next.swap(false, Ordering::SeqCst) {
                            break;
                        }
                        let sample = sink.pull_sample().unwrap();
                        feed.push(sample.buffer_owned().unwrap(), *size, Instant::now());
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                if end.is_some() {
                    feed.end();
                }
            });
            Ok(Box::new(guard) as Box<dyn Send>)
        };
        let source = FedSource::new(context?, start);
        Some(ScreenSession::open_fed(out.0, out.1, 30, 0, on_event, move || {
            Ok(source)
        }))
    }

    #[test]
    fn a_limited_feed_is_reported_until_the_session_closes() {
        let (on_event, events) = events();
        let session = ScreenSession::new(0, false, Memory::D3d12, Box::new(on_event));
        let feed = session.feed();
        feed.limited();
        assert_eq!(events.try_recv(), Ok(ScreenEvent::Limited));
        session.close();
        feed.limited();
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn fed_pictures_are_scaled_with_bars_and_follow_a_new_size() {
        let (on_event, events) = events();
        let stopped = Arc::new(AtomicBool::new(false));
        let next = Arc::new(AtomicBool::new(false));
        // 4:3 white, then 3:4, into 16:9.
        let Some(session) = fed_session(
            vec![(640, 480), (480, 640)],
            Arc::clone(&next),
            None,
            (1280, 720),
            on_event,
            Arc::clone(&stopped),
        ) else {
            return;
        };
        let (sender, buffers) = mpsc::sync_channel(1);
        let _tap = session.tap(1, move |buffer, _| {
            let _ = sender.try_send(buffer);
        });
        // The source's own size; no rate of its own: the session's.
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Playing {
                width: 640,
                height: 480,
                fps: 30
            }
        );
        let row = luma_row(&buffers.recv_timeout(WAIT).unwrap(), 360, 1280);
        for x in [0, 150, 1130, 1279] {
            assert!((15..=17).contains(&row[x]), "bar at {x}: {}", row[x]);
        }
        for x in [170, 640, 1110] {
            assert!((234..=236).contains(&row[x]), "picture at {x}: {}", row[x]);
        }
        next.store(true, Ordering::SeqCst);
        // 3:4 into 1280 × 720: 540 wide, bars of 370.
        let deadline = Instant::now() + WAIT;
        let tall = loop {
            let row = luma_row(&buffers.recv_timeout(WAIT).unwrap(), 360, 1280);
            if row[360] < 100 || Instant::now() > deadline {
                break row;
            }
        };
        for x in [5, 360, 920, 1275] {
            assert!((15..=17).contains(&tall[x]), "bar at {x}: {}", tall[x]);
        }
        for x in [380, 640, 900] {
            assert!((234..=236).contains(&tall[x]), "picture at {x}: {}", tall[x]);
        }
        assert!(!stopped.load(Ordering::SeqCst));
        session.close();
        // Closing drops what the starter gave: the pictures stop.
        assert!(stopped.load(Ordering::SeqCst));
        assert!(events.recv_timeout(Duration::from_millis(500)).is_err());
    }

    /// The capture works on the encoder's card, which may not be the default one (compatibility
    /// FR-004): the pipeline changes to it with the first picture and loses none. Skipped with one
    /// graphics card.
    #[test]
    fn pictures_of_a_second_card_come_whole_from_the_first_on() {
        for (pattern, want) in [("white", 234..=236), ("black", 15..=17)] {
            let Some(pictures) = card_pictures(1, 640, 480, pattern, None) else {
                return;
            };
            let (on_event, _events) = events();
            let (started, ready) = mpsc::sync_channel(1);
            let source = FedSource::new(pictures.context.clone(), move |feed| {
                let _ = started.send(feed);
                Ok(Box::new(()))
            });
            let session = ScreenSession::open_fed(1280, 720, 30, 6, on_event, move || Ok(source));
            let (sender, buffers) = mpsc::sync_channel(8);
            let _tap = session.tap(8, move |buffer, _| {
                let _ = sender.try_send(buffer);
            });
            let feed = ready.recv_timeout(WAIT).unwrap();
            for number in 0..5 {
                let picture = pictures.sink.pull_sample().unwrap().buffer_owned().unwrap();
                feed.push(picture, (640, 480), Instant::now());
                let luma = luma_row(&buffers.recv_timeout(WAIT).unwrap(), 360, 1280)[640];
                assert!(want.contains(&luma), "{pattern} picture {number}: {luma}");
            }
            session.close();
        }
    }

    #[test]
    fn a_tap_on_a_picture_that_does_not_change_begins_with_it() {
        let Some(pictures) = d3d11_pictures(640, 480, "white", None) else {
            return;
        };
        let (on_event, _events) = events();
        let (started, ready) = mpsc::sync_channel(1);
        let source = FedSource::new(pictures.context.clone(), move |feed| {
            let _ = started.send(feed);
            Ok(Box::new(()))
        });
        let session = ScreenSession::open_fed(1280, 720, 30, 5, on_event, move || Ok(source));
        let (sender, buffers) = mpsc::sync_channel(4);
        let _tap = session.tap(2, move |buffer, _| {
            let _ = sender.try_send(buffer);
        });
        let feed = ready.recv_timeout(WAIT).unwrap();
        let picture = pictures.sink.pull_sample().unwrap().buffer_owned().unwrap();
        feed.push(picture, (640, 480), Instant::now());
        buffers.recv_timeout(WAIT).unwrap();
        // Twice: View in preview, back, and again.
        for _ in 0..2 {
            let (sender, frames) = mpsc::sync_channel(4);
            let view = session.view(move |frame| {
                let _ = sender.try_send(frame);
            });
            let frame = frames.recv_timeout(WAIT).unwrap();
            let white = frame.planes()[0].bytes.as_slice()[360 * 1280 + 640];
            assert!((234..=236).contains(&white), "{white}");
            assert!(frames.recv_timeout(Duration::from_millis(200)).is_err());
            drop(view);
        }
        // The recording's tap got the picture once.
        assert!(buffers.try_recv().is_err());
        // Another consumer joining the session (the live, or the recording) begins with it too.
        let (sender, joined) = mpsc::sync_channel(4);
        let _joined = session.tap(2, move |buffer, _| {
            let _ = sender.try_send(buffer);
        });
        let white = luma_row(&joined.recv_timeout(WAIT).unwrap(), 360, 1280)[640];
        assert!((234..=236).contains(&white), "{white}");
        assert!(joined.recv_timeout(Duration::from_millis(200)).is_err());
        assert!(buffers.try_recv().is_err());
        session.close();
    }

    #[test]
    fn the_end_of_a_feed_is_lost() {
        let (on_event, events) = events();
        let stopped = Arc::new(AtomicBool::new(false));
        let next = Arc::default();
        let Some(session) = fed_session(vec![(320, 240)], next, Some(5), (320, 180), on_event, stopped) else {
            return;
        };
        let _tap = session.tap(2, |_, _| {});
        assert!(matches!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Playing { .. }
        ));
        assert_eq!(events.recv_timeout(WAIT).unwrap(), ScreenEvent::Lost);
        session.close();
    }

    #[test]
    fn a_capture_that_fails_is_the_sessions_error() {
        gst::init().unwrap();
        if gst::ElementFactory::find("d3d12upload").is_none() {
            return;
        }
        // Made ready, then started.
        let start_fails = || {
            let context = gst::Context::new("gst.d3d11.device.handle", true);
            Ok(FedSource::new(context, |_| Err("no capture".into())))
        };
        let prepares: [fn() -> Result<FedSource, String>; 2] = [|| Err("no capture".into()), start_fails];
        for prepare in prepares {
            let (on_event, events) = events();
            let session = ScreenSession::open_fed(320, 180, 30, 0, on_event, prepare);
            assert_eq!(
                events.recv_timeout(WAIT).unwrap(),
                ScreenEvent::Error("no capture".into())
            );
            session.close();
        }
    }
}
