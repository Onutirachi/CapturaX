//! Audio devices and the preview's audio streams (preview audio contracts/platform.md "Audio
//! devices" and "Audio session"): Windows through WASAPI, Linux through PipeWire.
//!
//! Every call returns at once (research R9): opening, reopening and closing are requests to the
//! session's own threads (Windows) or the `pipewire` thread (Linux), and every outcome comes back
//! as an event through the callback given at start or open. No call waits for a device, so a
//! stuck device can never freeze the window or keep the app from quitting.
//!
//! The platform layer does not know the bridge (`crates/audio`): a session hands the input's
//! samples to [`Samples::on_input`] and asks [`Samples::fill`] for the output's, both on the
//! audio threads; the app connects them to its bridge.
//!
//! A [`Capture`] is the recording's own stream (recording research R12): an input alone, shared,
//! on the session's machinery (Windows its `audio-in` thread, Linux an input stream outside the
//! preview's group), handing its samples to [`CaptureSamples::on_samples`]; or System or an app,
//! on Windows one process-loopback stream per app (research R10).

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use ::audio::layout::Layout;
use ::audio::resample;

use crate::os;

/// Which way an endpoint carries sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Flow {
    Input,
    Output,
}

/// How a device stores one sample. The streams always hand over `f32`; this is what the device
/// itself runs in, for the stats and the exclusive probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SampleFormat {
    F32,
    I32,
    /// 24 bits in the high bytes of a 32-bit container.
    I24In32,
    /// 24 bits packed in 3 bytes.
    I24,
    I16,
}

impl fmt::Display for SampleFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::F32 => "f32",
            Self::I32 => "i32",
            Self::I24In32 => "i24in32",
            Self::I24 => "i24",
            Self::I16 => "i16",
        })
    }
}

/// The format a device or a stream runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Format {
    /// Frames per second.
    pub rate: u32,
    /// Samples per frame, interleaved.
    pub channels: u16,
    /// Where each channel is heard.
    pub layout: Layout,
    pub sample: SampleFormat,
}

impl Format {
    /// A format whose channels are in the standard layout of their count.
    pub const fn standard(rate: u32, channels: u16, sample: SampleFormat) -> Self {
        Self {
            rate,
            channels,
            layout: Layout::standard(channels),
            sample,
        }
    }
}

/// What the bridge and the followers convert between: the streams hand over `f32` anyway.
impl From<Format> for resample::Format {
    fn from(format: Format) -> Self {
        Self {
            rate: format.rate,
            channels: format.channels,
            layout: format.layout,
        }
    }
}

impl fmt::Display for Format {
    /// `rate/channels/sample`, as the `[audio-source]` stats line writes it (contracts/stats.md).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.rate, self.channels, self.sample)
    }
}

/// One audio input or output of the computer (data-model.md "Audio endpoint").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// Stable key: the Windows endpoint id (`{0.0.1.00000000}.{guid}`), the Linux `node.name`.
    pub id: String,
    /// The name shown: [`Endpoint::base_name`], numbered " (2)", " (3)" when repeated within its
    /// flow (as video devices, device preview FR-003).
    pub name: String,
    /// The system's name: the Windows friendly name, the Linux `node.description`.
    pub base_name: String,
    pub flow: Flow,
    /// The physical device's key for pairing (research R5): the Windows container id (lowercase,
    /// no braces), the Linux USB path without the interface suffix. None when the system gives
    /// none (virtual devices).
    pub link: Option<String>,
    /// What the device runs in; None when the system does not say.
    pub format: Option<Format>,
}

/// Numbers repeated names " (2)", " (3)" in list order, separately for inputs and outputs; the
/// first keeps its name. The monitor numbers its first list; the app numbers its own list again
/// after each add or remove.
pub fn numbered(endpoints: &mut [Endpoint]) {
    for i in 0..endpoints.len() {
        let earlier = endpoints[..i]
            .iter()
            .filter(|e| e.flow == endpoints[i].flow && e.base_name == endpoints[i].base_name)
            .count();
        endpoints[i].name = if earlier == 0 {
            endpoints[i].base_name.clone()
        } else {
            format!("{} ({})", endpoints[i].base_name, earlier + 1)
        };
    }
}

/// What the audio monitor reports (research R6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioEvent {
    /// The endpoints present at start and the system default output; sent once, before any
    /// other event but [`AudioEvent::Connected`].
    Listed {
        inputs: Vec<Endpoint>,
        outputs: Vec<Endpoint>,
        default_output: Option<String>,
    },
    /// An endpoint came (plugged in, enabled).
    Added(Endpoint),
    /// The id of an endpoint that left.
    Removed(String),
    /// The system default output changed; None when there is none.
    DefaultOutput(Option<String>),
    /// Linux: whether there is a connection to PipeWire, said when it changes. False at start
    /// when PipeWire does not answer (`Listed` then comes after the true) and when a connection
    /// is lost, before its endpoints are `Removed`; true before those of the new one.
    Connected(bool),
    /// Linux: PipeWire answers and lists no input and no output, so the system's sound does not go
    /// through it (compatibility FR-026), said when it changes. True only after a connection's full
    /// list; false once an endpoint is listed, or with the connection lost.
    NoSound(bool),
}

/// Why an audio side could not open or stopped (research R7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// The device left.
    Gone,
    /// Another app holds the device in exclusive mode (Windows).
    InUse,
    /// A stream that was running was cut off while its device stayed (Windows: the audio service
    /// restarted, the device's format changed, another app took the device), or a reopen after
    /// that found it still cut off. Never from a first open.
    Reset,
    /// The system's microphone privacy switch refuses the input (Windows).
    Blocked,
    /// The device accepts no format the app can use.
    Format,
    /// This kind of capture is not available here (yet).
    Unsupported,
    /// Anything else, with the system's text.
    Failed(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => f.write_str("the device is gone"),
            Self::InUse => f.write_str("another app is using the device"),
            Self::Reset => f.write_str("the device was reset"),
            Self::Blocked => f.write_str("the microphone privacy switch blocks the device"),
            Self::Format => f.write_str("no usable format"),
            Self::Unsupported => f.write_str("not supported"),
            Self::Failed(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for AudioError {}

/// The running audio monitor; stops when dropped.
pub struct Monitor {
    _os: os::audio::Monitor,
}

impl Monitor {
    /// Starts watching the system's audio endpoints. `on_event` runs on the monitor's thread and
    /// must not block; [`AudioEvent::Listed`] comes first, or [`AudioEvent::Connected`] with
    /// false when PipeWire does not answer. Errs when the system's device list cannot be read at
    /// all.
    pub fn start(on_event: impl Fn(AudioEvent) + Send + Sync + 'static) -> Result<Self, AudioError> {
        Ok(Self {
            _os: os::audio::Monitor::start(Arc::new(on_event))?,
        })
    }
}

/// The audio link of a video device, for pairing (FR-007, research R5): the Windows container id
/// of the Media Foundation device (`mf:` id), the Linux USB path from the V4L2 id's bus path
/// without the interface suffix. Formatted as [`Endpoint::link`]; None when the system gives
/// none. Reads the system's device tree; does not open the device.
pub fn video_link(video_id: &str) -> Option<String> {
    os::audio::video_link(video_id)
}

/// One side of an audio session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Input,
    Output,
}

/// How a side opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StreamMode {
    /// Through the system's mixer.
    Shared,
    /// The device alone (Windows).
    Exclusive,
    /// Exclusive was asked and refused, for any reason but a device that left, so the side opened shared;
    /// not asked again until the next open.
    SharedAfterInUse,
}

impl fmt::Display for StreamMode {
    /// As the stats write it (contracts/stats.md).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Shared => "shared",
            Self::Exclusive => "exclusive",
            Self::SharedAfterInUse => "shared-in-use",
        })
    }
}

/// What an audio session opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRequest {
    /// Carried by every event of the session, so the app can ignore an older session's events.
    pub number: u64,
    /// The input endpoint's id; None opens only the output (an output-only session, for the
    /// app's sounds: screenshot research R10), which never calls [`Samples::on_input`].
    pub input: Option<String>,
    /// The output endpoint's id; None follows the system default output.
    pub output: Option<String>,
    /// Try the device alone first (Windows; ignored on Linux).
    pub input_exclusive: bool,
    pub output_exclusive: bool,
}

/// What an audio session reports.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    /// A side opened (at open or after a reopen); samples flow.
    Opened {
        number: u64,
        side: Side,
        mode: StreamMode,
        /// What the device runs in. On Linux PipeWire converts between it and the stream, so the
        /// samples' own rate and channels are the ones [`Samples`] is called with.
        format: Format,
        /// The period the side opened with.
        period_ms: f64,
        /// The latency the stream reports (Windows `GetStreamLatency`, Linux the
        /// `pw_stream_get_time` delay); None when it does not say.
        reported_latency_ms: Option<f64>,
    },
    /// A side could not open or stopped; the other side keeps running.
    Error { number: u64, side: Side, error: AudioError },
    /// Every side closed and released its device, after [`Session::close`].
    Closed { number: u64 },
}

/// Where a session's samples go and come from; called on the audio threads, so each call must
/// return quickly and never block. The `format` of a call is the samples' own: on Windows the
/// device's, on Linux the graph's rate and the device's channels with `f32` as the sample format.
pub trait Samples: Send + Sync {
    /// The input's samples, `f32` interleaved in `format`'s rate and channels. `captured` is
    /// when the first of them was captured (recording research R2): Windows the QPC position
    /// `IAudioCaptureClient::GetBuffer` gives; Linux `pw_stream_get_time`'s `now` minus its
    /// delay; the call's own time when the system does not say.
    fn on_input(&self, samples: &[f32], format: Format, captured: Instant);
    /// Fills the output's samples, `f32` interleaved in `format`'s rate and channels; silence is
    /// zeros.
    fn fill(&self, out: &mut [f32], format: Format);
}

/// A running audio session: an input and an output, or an output alone (research R2, R3).
/// Closes when dropped.
pub struct Session {
    os: os::audio::Session,
    closed: bool,
}

impl Session {
    /// Asks for the sides to open and returns at once; each side reports `Opened` or `Error`
    /// through `on_event`, from the audio threads.
    pub fn open(
        request: SessionRequest,
        samples: Arc<dyn Samples>,
        on_event: impl Fn(SessionEvent) + Send + Sync + 'static,
    ) -> Self {
        Self {
            os: os::audio::Session::open(request, samples, Arc::new(on_event)),
            closed: false,
        }
    }

    /// Closes the input and opens `input` in its place; reports as at open. Ignored by an
    /// output-only session.
    pub fn reopen_input(&self, input: String, exclusive: bool) {
        self.os.reopen_input(input, exclusive);
    }

    /// Closes the output and opens `output` (None: the system default) in its place; reports as
    /// at open.
    pub fn reopen_output(&self, output: Option<String>, exclusive: bool) {
        self.os.reopen_output(output, exclusive);
    }

    /// Asks both sides to stop and release their devices; `Closed` follows. Returns at once.
    pub fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            self.os.close();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

/// Whether a [`CaptureTarget::System`] capture comes in parts: Windows one per app (research
/// R10); Linux one stream from the app's own sink (R11). An app's capture always does.
pub const SYSTEM_IN_PARTS: bool = cfg!(windows);

/// Whether [`CaptureTarget::System`] and [`CaptureTarget::App`] can be captured here
/// (compatibility FR-025): false on a Windows without process loopback, always true on Linux.
/// Read again when shown: a refused capture can change it.
pub fn app_sound() -> bool {
    os::audio::app_sound()
}

/// What a capture records (recording contracts/platform.md "Audio capture").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureTarget {
    /// An audio input endpoint by id, shared mode.
    Input(String),
    /// Every app except these keys (and CapturaX). Windows: one process-loopback stream per app,
    /// each a part (research R10); Linux: one stream from the app's own sink (R11).
    System { exclude: Vec<String> },
    /// One app by key: Windows one part per process tree of the app; Linux one part, the app's
    /// nodes summed in its own sink.
    App(String),
}

/// What a capture reports, from its own threads.
#[derive(Debug, Clone, PartialEq)]
pub enum CaptureEvent {
    /// The stream opened; samples flow. `format` is what the device runs in; each
    /// [`CaptureSamples::on_samples`] call carries the samples' own. System and App on Windows:
    /// the capture is ready (what each part asks for), and parts follow as apps play.
    Opened {
        format: Format,
    },
    /// System and App on Windows: a stream for one process tree joined or left; `part` in
    /// [`CaptureSamples::on_samples`] names it. Parts are never reused; none is removed by the
    /// capture's close (`Closed` ends them all).
    PartAdded(u64),
    PartRemoved(u64),
    /// The stream could not open or stopped (the device left: [`AudioError::Gone`]). It is not
    /// opened again: the caller opens a new capture.
    Error(AudioError),
    /// The capture released its device, after [`Capture::close`].
    Closed,
}

/// Where a capture's samples go; called on the audio threads, so each call must return quickly
/// and never block.
pub trait CaptureSamples: Send + Sync {
    /// `samples` are `f32` interleaved in `format`'s rate and channels; `captured` is when the
    /// first of them was captured, as [`Samples::on_input`]'s. `part` is 0 for a single stream.
    fn on_samples(&self, part: u64, samples: &[f32], format: Format, captured: Instant);
}

/// A running capture; closes when dropped.
pub struct Capture {
    inner: Inner,
    on_event: OnCaptureEvent,
    closed: bool,
}

/// What runs a capture.
enum Inner {
    /// An input: an input-only session.
    Input(os::audio::Session),
    /// System or an app (Windows: process loopback, research R10).
    Apps(os::audio::Loopback),
    /// A target this system cannot capture: the thread that reports the error; `Closed` waits
    /// for it.
    Refused(Option<std::thread::JoinHandle<()>>),
}

impl Capture {
    /// Asks for the capture to open and returns at once; it reports `Opened` or `Error` through
    /// `on_event`, from another thread.
    pub fn open(
        target: CaptureTarget,
        samples: Arc<dyn CaptureSamples>,
        on_event: impl Fn(CaptureEvent) + Send + Sync + 'static,
    ) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let on_event: OnCaptureEvent = Arc::new(on_event);
        let forward = Arc::clone(&on_event);
        let inner = match target {
            CaptureTarget::Input(input) => Inner::Input(os::audio::Session::open_input(
                NEXT.fetch_add(1, Ordering::Relaxed),
                input,
                Arc::new(Feed(samples)),
                Arc::new(move |event| {
                    if let Some(event) = capture_event(event) {
                        forward(event);
                    }
                }),
            )),
            target @ (CaptureTarget::System { .. } | CaptureTarget::App(_)) => {
                match os::audio::Loopback::open(target, samples, Arc::clone(&on_event)) {
                    Ok(loopback) => Inner::Apps(loopback),
                    Err(error) => Inner::Refused(Some(std::thread::spawn(move || {
                        forward(CaptureEvent::Error(error));
                    }))),
                }
            }
        };
        Self {
            inner,
            on_event,
            closed: false,
        }
    }

    /// Asks the capture to stop and release its device; `Closed` follows. Returns at once.
    pub fn close(&mut self) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        match &mut self.inner {
            Inner::Input(session) => session.close(),
            Inner::Apps(loopback) => loopback.close(),
            Inner::Refused(refused) => {
                let (refused, on_event) = (refused.take(), Arc::clone(&self.on_event));
                std::thread::spawn(move || {
                    if let Some(refused) = refused {
                        let _ = refused.join();
                    }
                    on_event(CaptureEvent::Closed);
                });
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.close();
    }
}

/// A capture's samples through the session's input.
struct Feed(Arc<dyn CaptureSamples>);

impl Samples for Feed {
    fn on_input(&self, samples: &[f32], format: Format, captured: Instant) {
        self.0.on_samples(0, samples, format, captured);
    }

    /// A capture has no output.
    fn fill(&self, _out: &mut [f32], _format: Format) {}
}

/// A capture's event from its input-only session's; None for what a capture does not report.
fn capture_event(event: SessionEvent) -> Option<CaptureEvent> {
    match event {
        SessionEvent::Opened {
            side: Side::Input,
            format,
            ..
        } => Some(CaptureEvent::Opened { format }),
        SessionEvent::Error {
            side: Side::Input,
            error,
            ..
        } => Some(CaptureEvent::Error(error)),
        SessionEvent::Closed { .. } => Some(CaptureEvent::Closed),
        SessionEvent::Opened { side: Side::Output, .. } | SessionEvent::Error { side: Side::Output, .. } => None,
    }
}

/// A capture's event callback.
type OnCaptureEvent = Arc<dyn Fn(CaptureEvent) + Send + Sync>;

/// The event callback shared by a session's threads.
pub(crate) type OnSessionEvent = Arc<dyn Fn(SessionEvent) + Send + Sync>;
/// The monitor's event callback.
pub(crate) type OnAudioEvent = Arc<dyn Fn(AudioEvent) + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(id: &str, name: &str, flow: Flow) -> Endpoint {
        Endpoint {
            id: id.into(),
            name: String::new(),
            base_name: name.into(),
            flow,
            link: None,
            format: None,
        }
    }

    #[test]
    fn repeated_names_are_numbered_per_flow() {
        let mut endpoints = vec![
            endpoint("a", "USB Audio", Flow::Input),
            endpoint("b", "USB Audio", Flow::Output),
            endpoint("c", "USB Audio", Flow::Input),
            endpoint("d", "Speakers", Flow::Output),
            endpoint("e", "USB Audio", Flow::Input),
        ];
        numbered(&mut endpoints);
        let names: Vec<_> = endpoints.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            ["USB Audio", "USB Audio", "USB Audio (2)", "Speakers", "USB Audio (3)"]
        );
        // After the first leaves, the next one takes the plain name.
        endpoints.remove(0);
        numbered(&mut endpoints);
        assert_eq!(endpoints[1].name, "USB Audio");
        assert_eq!(endpoints[3].name, "USB Audio (2)");
    }

    const FORMAT: Format = Format::standard(48000, 2, SampleFormat::F32);

    #[test]
    fn a_capture_reports_its_inputs_events() {
        let opened = SessionEvent::Opened {
            number: 1,
            side: Side::Input,
            mode: StreamMode::Shared,
            format: FORMAT,
            period_ms: 10.0,
            reported_latency_ms: None,
        };
        assert_eq!(capture_event(opened), Some(CaptureEvent::Opened { format: FORMAT }));
        let gone = SessionEvent::Error {
            number: 1,
            side: Side::Input,
            error: AudioError::Gone,
        };
        assert_eq!(capture_event(gone), Some(CaptureEvent::Error(AudioError::Gone)));
        assert_eq!(
            capture_event(SessionEvent::Closed { number: 1 }),
            Some(CaptureEvent::Closed)
        );
        let output = SessionEvent::Error {
            number: 1,
            side: Side::Output,
            error: AudioError::Gone,
        };
        assert_eq!(capture_event(output), None);
    }

    /// The events a capture reports, in order, until `Closed` (at most 5 s each).
    fn events(target: CaptureTarget) -> Vec<CaptureEvent> {
        struct Ignore;
        impl CaptureSamples for Ignore {
            fn on_samples(&self, _: u64, _: &[f32], _: Format, _: Instant) {}
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let sender = std::sync::Mutex::new(sender);
        let mut capture = Capture::open(target, Arc::new(Ignore), move |event| {
            let _ = sender.lock().unwrap().send(event);
        });
        let wait = std::time::Duration::from_secs(5);
        let mut events = vec![receiver.recv_timeout(wait).unwrap()];
        capture.close();
        while events.last() != Some(&CaptureEvent::Closed) {
            events.push(receiver.recv_timeout(wait).unwrap());
        }
        events
    }

    /// Opens and closes at once (research R11): `Opened` once the sink's monitor gives samples, an
    /// app's one part, then `Closed`.
    #[cfg(target_os = "linux")]
    #[test]
    fn system_and_app_captures_open_and_close() {
        for (target, part) in [
            (CaptureTarget::System { exclude: vec![] }, None),
            (
                CaptureTarget::App("capturax.test.none".into()),
                Some(CaptureEvent::PartAdded(1)),
            ),
        ] {
            let events = events(target.clone());
            // Without PipeWire running (a build machine), the capture fails instead.
            if matches!(events[0], CaptureEvent::Error(AudioError::Failed(_))) {
                assert_eq!(events[1..], [CaptureEvent::Closed], "{target:?}");
                continue;
            }
            assert!(
                matches!(events[0], CaptureEvent::Opened { .. }),
                "{target:?}: {events:?}"
            );
            assert_eq!(events[1..events.len() - 1], *part.as_slice(), "{target:?}");
            assert_eq!(events.last(), Some(&CaptureEvent::Closed));
        }
    }

    /// Opens and closes at once: `Opened` first, `Closed` last, and the parts that joined meanwhile
    /// (apps playing on the machine) each added before it is removed.
    #[cfg(windows)]
    #[test]
    fn system_and_app_captures_open_and_close() {
        for target in [
            CaptureTarget::System { exclude: vec![] },
            CaptureTarget::App("capturax.test.none".into()),
        ] {
            let events = events(target.clone());
            assert!(
                matches!(events[0], CaptureEvent::Opened { .. }),
                "{target:?}: {events:?}"
            );
            assert_eq!(events.last(), Some(&CaptureEvent::Closed));
            let mut added = std::collections::HashSet::new();
            for event in &events[1..events.len() - 1] {
                match event {
                    CaptureEvent::PartAdded(part) => assert!(added.insert(*part), "{events:?}"),
                    CaptureEvent::PartRemoved(part) => assert!(added.contains(part), "{events:?}"),
                    other => panic!("{target:?}: {other:?} in {events:?}"),
                }
            }
            if matches!(target, CaptureTarget::App(_)) {
                assert_eq!(events.len(), 2, "{events:?}");
            }
        }
    }

    #[test]
    fn a_missing_input_is_gone() {
        let missing = if cfg!(windows) {
            "{0.0.1.00000000}.{00000000-0000-0000-0000-000000000000}"
        } else {
            "capturax.test.missing"
        };
        let events = events(CaptureTarget::Input(missing.into()));
        // Without PipeWire running (a build machine), the capture fails instead.
        assert!(
            matches!(events[0], CaptureEvent::Error(AudioError::Gone | AudioError::Failed(_))),
            "{events:?}"
        );
        assert_eq!(events[1..], [CaptureEvent::Closed]);
    }

    #[test]
    fn formats_and_modes_print_as_the_stats_write_them() {
        let format = Format::standard(48000, 2, SampleFormat::I24In32);
        assert_eq!(format.to_string(), "48000/2/i24in32");
        assert_eq!(StreamMode::SharedAfterInUse.to_string(), "shared-in-use");
        assert_eq!(StreamMode::Exclusive.to_string(), "exclusive");
    }
}
