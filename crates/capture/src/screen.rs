//! A screen or window capture for the recording (recording spec, research R7, contracts/record.md
//! `ScreenSession`):
//!
//! ```text
//! d3d12screencapturesrc capture-api=wgc show-border=false show-cursor=true tonemap=reinhard
//!   ! video/x-raw(memory:D3D12Memory),framerate=<fps>
//!   ! d3d12convert add-borders=true
//!   ! video/x-raw(memory:D3D12Memory),format=NV12,width=<w>,height=<h>,colorimetry=<limited>
//!   ! tee ─ taps
//! ```
//!
//! The frames stay in D3D12 memory, already in the recording's fixed size (black bars keep the
//! aspect, FR-012) and in limited range (research R6): the recording takes them as they are
//! (`record::pipeline::InputMemory::D3d12`). Windows only; elsewhere the session reports an
//! error (the Linux portal source is task T038).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gst::prelude::*;

use crate::frame::{self, Range};
use crate::tap::{Tap, Taps};

/// What a screen session captures (research R7). Handles come from `crates/platform`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenSource {
    /// A screen by its current `HMONITOR`.
    Monitor { handle: u64 },
    /// A window by its `HWND`: its client area, or with `title_bar` the whole window (FR-011a).
    Window { handle: u64, title_bar: bool },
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
}

type EventSink = dyn Fn(ScreenEvent) + Send + Sync;

/// How the pipeline's source is made.
enum Source {
    Screen(ScreenSource),
    /// Tests: `videotestsrc` uploaded to D3D12 as BGRA, as the capture gives; `frames` ends the
    /// stream after that many.
    #[cfg(test)]
    Test {
        width: u32,
        height: u32,
        pattern: &'static str,
        frames: Option<u32>,
    },
}

struct Shared {
    session: u64,
    taps: Arc<Taps>,
    closed: AtomicBool,
    /// `Lost` or `Error` was sent: nothing more.
    ended: AtomicBool,
    playing: AtomicBool,
    /// A frame went through: an error now means a screen left (`Lost`).
    framed: AtomicBool,
    monitor: bool,
    on_event: Box<EventSink>,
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
}

/// One screen or window capture, scaled with borders into `width × height` NV12 in D3D12 memory.
/// Closes on [`ScreenSession::close`] or drop.
pub struct ScreenSession {
    shared: Arc<Shared>,
}

impl ScreenSession {
    /// Opens a capture of `source` at `fps` into `width × height` (even numbers). Returns at once:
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
        let this = Self::new(
            session,
            matches!(source, ScreenSource::Monitor { .. }),
            Box::new(on_event),
        );
        this.start(Source::Screen(source), width, height, fps);
        this
    }

    fn new(session: u64, monitor: bool, on_event: Box<EventSink>) -> ScreenSession {
        ScreenSession {
            shared: Arc::new(Shared {
                session,
                taps: Taps::new(session),
                closed: AtomicBool::new(false),
                ended: AtomicBool::new(false),
                playing: AtomicBool::new(false),
                framed: AtomicBool::new(false),
                monitor,
                on_event,
            }),
        }
    }

    fn start(&self, source: Source, width: u32, height: u32, fps: u32) {
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name(format!("screen-{}-open", shared.session))
            .spawn(move || {
                let started = Instant::now();
                let pipeline = match build(&source, width, height, fps, &shared) {
                    Ok(pipeline) => pipeline,
                    Err(text) => {
                        log::error!("session {}: {text}", shared.session);
                        shared.event(ScreenEvent::Error(text));
                        return;
                    }
                };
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

    /// Adds a branch after the scaling (research R1) whose buffers, NV12 in D3D12 memory, reach
    /// `on_buffer` with their capture time on the branch's own streaming thread. Works before the
    /// pipeline exists and while it plays. Removed by dropping the [`Tap`].
    pub fn tap(&self, depth: u32, on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static) -> Tap {
        self.shared
            .taps
            .add(depth, self.shared.closed.load(Ordering::SeqCst), on_buffer)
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
        (source_width, source_height): (u32, u32),
        pattern: &'static str,
        frames: Option<u32>,
        (width, height, fps): (u32, u32, u32),
        on_event: impl Fn(ScreenEvent) + Send + Sync + 'static,
    ) -> ScreenSession {
        let this = Self::new(0, false, Box::new(on_event));
        this.start(
            Source::Test {
                width: source_width,
                height: source_height,
                pattern,
                frames,
            },
            width,
            height,
            fps,
        );
        this
    }
}

impl Drop for ScreenSession {
    fn drop(&mut self) {
        self.close();
    }
}

fn make(name: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(name)
        .build()
        .map_err(|_| format!("the GStreamer element {name} is missing"))
}

fn to_i32(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The capture element for a screen or window (research R7).
fn capture(source: ScreenSource) -> Result<gst::Element, String> {
    // `capture-api` first: the window properties exist only for WGC.
    let element = gst::ElementFactory::make("d3d12screencapturesrc")
        .name("source")
        .property_from_str("capture-api", "wgc")
        .build()
        .map_err(|_| "the GStreamer element d3d12screencapturesrc is missing".to_string())?;
    element.set_property("show-border", false);
    element.set_property("show-cursor", true);
    // An HDR screen recorded in SDR with normal-looking colors (edge cases).
    element.set_property_from_str("tonemap", "reinhard");
    match source {
        ScreenSource::Monitor { handle } => element.set_property("monitor-handle", handle),
        ScreenSource::Window { handle, title_bar } => {
            element.set_property("window-handle", handle);
            element.set_property_from_str("window-capture-mode", if title_bar { "default" } else { "client" });
        }
    }
    Ok(element)
}

/// The scaled frames' caps: NV12 in D3D12 memory, `width × height`, square pixels (so the
/// conversion adds bars rather than stretching), limited range (research R6).
pub fn output_caps(width: u32, height: u32) -> gst::Caps {
    gst::Caps::builder("video/x-raw")
        .features(["memory:D3D12Memory"])
        .field("format", "NV12")
        .field("width", to_i32(width))
        .field("height", to_i32(height))
        .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
        .field("colorimetry", frame::colorimetry(height, Range::Limited).to_string())
        .build()
}

fn build(source: &Source, width: u32, height: u32, fps: u32, shared: &Arc<Shared>) -> Result<gst::Pipeline, String> {
    let pipeline = gst::Pipeline::with_name(&format!("screen-{}", shared.session));
    let mut chain: Vec<gst::Element> = match source {
        Source::Screen(screen) => vec![capture(*screen)?],
        #[cfg(test)]
        Source::Test {
            width,
            height,
            pattern,
            frames,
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
            vec![test, caps, make("d3d12upload")?]
        }
    };
    let rate = make("capsfilter")?;
    rate.set_property(
        "caps",
        gst::Caps::builder("video/x-raw")
            .features(["memory:D3D12Memory"])
            .field("framerate", gst::Fraction::new(to_i32(fps.max(1)), 1))
            .build(),
    );
    let convert = make("d3d12convert")?;
    convert.set_property("add-borders", true);
    let scaled = make("capsfilter")?;
    scaled.set_property("caps", output_caps(width, height));
    let tee = gst::ElementFactory::make("tee")
        .name("tee")
        .property("allow-not-linked", true)
        .build()
        .map_err(|_| "the GStreamer element tee is missing".to_string())?;
    chain.extend([rate.clone(), convert, scaled, tee.clone()]);
    pipeline.add_many(&chain).map_err(|e| format!("pipeline: {e}"))?;
    gst::Element::link_many(&chain).map_err(|e| format!("pipeline: {e}"))?;

    // Playing: the source's first caps, its own size and rate.
    if let Some(pad) = rate.static_pad("sink") {
        let weak = Arc::downgrade(shared);
        pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
            if let Some(gst::PadProbeData::Event(event)) = &info.data
                && let gst::EventView::Caps(caps) = event.view()
                && let Some(shared) = weak.upgrade()
                && let Ok(video) = gst_video::VideoInfo::from_caps(caps.caps())
            {
                log::info!(
                    "session {}: source {}x{} {} {}/{}",
                    shared.session,
                    video.width(),
                    video.height(),
                    video.format().to_str(),
                    video.fps().numer(),
                    video.fps().denom()
                );
                if !shared.playing.swap(true, Ordering::SeqCst) {
                    let rate = video.fps();
                    let fps = if rate.numer() > 0 && rate.denom() > 0 {
                        (f64::from(rate.numer()) / f64::from(rate.denom())).round() as u32
                    } else {
                        fps
                    };
                    shared.event(ScreenEvent::Playing {
                        width: video.width(),
                        height: video.height(),
                        fps,
                    });
                }
            }
            gst::PadProbeReturn::Ok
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
                    Some(gst::PadProbeData::Buffer(_)) => {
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

/// Logs every error and warning; the first error ends the session: a screen that gave frames has
/// left (`Lost`, research R7), anything else is an `Error`.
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
            if shared.monitor && shared.framed.load(Ordering::SeqCst) {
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
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(10);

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

    /// The luma of row `y` of an NV12 buffer in D3D12 memory (mapped through a staging copy).
    fn luma_row(buffer: &gst::Buffer, y: usize, width: usize) -> Vec<u8> {
        let meta = buffer.meta::<gst_video::VideoMeta>().expect("a video meta");
        let (offset, stride) = (meta.offset()[0], meta.stride()[0] as usize);
        let map = buffer.map_readable().unwrap();
        let start = offset + y * stride;
        map[start..start + width].to_vec()
    }

    /// The D3D12 elements exist (Windows); the tests pass without them.
    fn d3d12() -> bool {
        gst::init().unwrap();
        gst::ElementFactory::find("d3d12upload").is_some()
    }

    #[test]
    fn a_picture_is_scaled_with_bars_into_limited_nv12() {
        if !d3d12() {
            return;
        }
        let (on_event, events) = events();
        // 4:3 white into 16:9: bars of 160 pixels on each side.
        let session = ScreenSession::open_test((640, 480), "white", None, (1280, 720, 30), on_event);
        let (sender, buffers) = mpsc::sync_channel(4);
        let _tap = session.tap(2, move |buffer, _| {
            let _ = sender.try_send(buffer);
        });
        assert_eq!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Playing {
                width: 640,
                height: 480,
                fps: 30
            }
        );
        let buffer = buffers.recv_timeout(WAIT).unwrap();
        let row = luma_row(&buffer, 360, 1280);
        for x in [0, 80, 150, 1130, 1200, 1279] {
            assert!((15..=17).contains(&row[x]), "bar at {x}: {}", row[x]);
        }
        for x in [170, 640, 1110] {
            assert!((234..=236).contains(&row[x]), "picture at {x}: {}", row[x]);
        }
        session.close();
    }

    #[test]
    fn a_source_that_changes_size_keeps_the_size_with_new_bars() {
        if !d3d12() {
            return;
        }
        let (on_event, events) = events();
        // A window resized from wide (16:9) to tall (3:4).
        let session = ScreenSession::open_test((640, 360), "white", None, (1280, 720, 30), on_event);
        let (sender, buffers) = mpsc::sync_channel(1);
        let _tap = session.tap(1, move |buffer, _| {
            let _ = sender.try_send(buffer);
        });
        assert!(matches!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Playing { .. }
        ));
        let wide = luma_row(&buffers.recv_timeout(WAIT).unwrap(), 360, 1280);
        assert!((234..=236).contains(&wide[5]), "no bars when wide: {}", wide[5]);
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
            let meta = buffer.meta::<gst_video::VideoMeta>().unwrap();
            assert_eq!((meta.width(), meta.height()), (1280, 720));
            let row = luma_row(&buffer, 360, 1280);
            if row[5] < 100 || std::time::Instant::now() > deadline {
                break row;
            }
        };
        for x in [5, 360, 920, 1275] {
            assert!((15..=17).contains(&tall[x]), "bar at {x}: {}", tall[x]);
        }
        for x in [380, 640, 900] {
            assert!((234..=236).contains(&tall[x]), "picture at {x}: {}", tall[x]);
        }
        session.close();
    }

    #[test]
    fn the_end_of_the_stream_is_lost() {
        if !d3d12() {
            return;
        }
        let (on_event, events) = events();
        let session = ScreenSession::open_test((320, 240), "ball", Some(10), (320, 180, 30), on_event);
        let _tap = session.tap(2, |_, _| {});
        assert!(matches!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Playing { .. }
        ));
        assert_eq!(events.recv_timeout(WAIT).unwrap(), ScreenEvent::Lost);
        session.close();
    }

    #[test]
    fn nothing_is_reported_after_close() {
        if !d3d12() {
            return;
        }
        let (on_event, events) = events();
        let session = ScreenSession::open_test((320, 240), "ball", Some(30), (320, 180, 30), on_event);
        assert!(matches!(
            events.recv_timeout(WAIT).unwrap(),
            ScreenEvent::Playing { .. }
        ));
        session.close();
        assert!(events.recv_timeout(Duration::from_millis(1500)).is_err());
    }
}
