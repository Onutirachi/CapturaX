//! The screen source's executor: the handles of the screen, window or cast each consumer holds
//! (the portal's session and stream, the feed's last frame, the precise timers) and the screen
//! hub's calls for them. The hub keeps the screen and window sessions, shared by the consumers
//! (direct link research R12); a portal cast is the consumer's own. A hold and a release are the
//! logic's commands: a hold takes the panel's lent stream from the cast service, a release leaves
//! its portal session still alive there for the panel's tab.

pub mod sessions;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use capture::{ScreenEvent, ScreenSession, ScreenSource, Tap};
use platform::screencast::{Cast, CastEvent, CastKind, ScreenCast};
use record::pipeline::{Recorder, VideoInput};

use super::logic::{CastNews, Command, Event, Hold, Holds, Input, Probe, Report, Target};
use crate::features::Shared;
use crate::features::view::ViewSink;
use crate::panels::Panel;
use crate::services::cast::OpenCast;
use crate::services::screens::{self, Acquired, Consumer, Key, Slot, WindowState};
use crate::services::sources::{self, Hub, Sessions};
pub use sessions::{OnBuffer, ScreenSessions};

/// The app's screen hub.
pub type ScreenHub = screens::Hub<ScreenSessions>;

/// The portal's open session and its taps.
struct Open {
    tap: Tap,
    /// **View in preview**'s tap while it shows the source (FR-015, research R17).
    view: Option<Tap>,
    session: ScreenSession,
    /// The tap saw a frame.
    framed: Arc<AtomicBool>,
}

impl Open {
    fn close(self) {
        drop(self.view);
        drop(self.tap);
        self.session.close();
    }
}

/// Where a held source's frames go.
#[derive(Default)]
struct Sink {
    /// The recorder's video, once attached.
    video: Option<VideoInput>,
    /// The last frame. A screen or window that does not change gives no other, and a pipeline built
    /// after it came begins with it: at a start, and the live's at an Apply (direct link FR-006).
    last: Option<gst::Buffer>,
}

impl Sink {
    /// A frame of the source: kept; the recorder's video it goes to, once attached.
    fn frame(&mut self, buffer: &gst::Buffer) -> Option<VideoInput> {
        self.last = Some(buffer.clone());
        self.video.clone()
    }

    /// Feeds `video` from now on, beginning with the last frame the source gave.
    fn feed(&mut self, video: VideoInput) {
        if let Some(last) = self.last.clone() {
            video.push(last, Instant::now());
        }
        self.video = Some(video);
    }
}

/// The handles of the source a consumer holds.
struct Handles {
    /// The portal's open session.
    open: Option<Open>,
    /// The portal's: where **View in preview** sends its frames while on: every session opened
    /// meanwhile gets the view's tap. A screen or window's view tap is the hub's.
    view: Option<ViewSink>,
    /// Where the feed tap pushes.
    sink: Arc<Mutex<Sink>>,
    /// Linux: the portal's stream (its descriptor stays open as long as the session) and the
    /// portal session, closed after the screen session.
    stream: Option<Cast>,
    cast: Option<ScreenCast>,
    /// Precise timers while a screen is held (recording research R7, Pacing).
    _timers: platform::TimerGuard,
}

impl Handles {
    fn new() -> Self {
        Self {
            open: None,
            view: None,
            sink: Arc::default(),
            stream: None,
            cast: None,
            _timers: platform::precise_timers(),
        }
    }

    fn sink(&self) -> MutexGuard<'_, Sink> {
        self.sink.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the feed tap does: keep the frame, and push it into the recorder's video once attached.
    fn on_buffer(&self) -> sources::OnBuffer {
        let sink = Arc::clone(&self.sink);
        Arc::new(move |buffer, captured| {
            let video = sink.lock().unwrap_or_else(|e| e.into_inner()).frame(&buffer);
            if let Some(video) = video {
                video.push(buffer, captured);
            }
        })
    }

    /// Opens the portal's session on its stream (closing the one open) at `size`, numbered
    /// `number`, tapped for `consumer`; false without a stream.
    fn open_portal(
        &mut self,
        consumer: Consumer,
        number: u64,
        size: screens::Size,
        proxy: &crate::core::Proxy,
    ) -> bool {
        if let Some(open) = self.open.take() {
            open.close();
        }
        let Some(stream) = self.stream.as_ref() else {
            return false;
        };
        let source = ScreenSource::Portal {
            fd: stream.raw_fd(),
            node: stream.node,
        };
        let events = proxy.clone();
        let session = ScreenSession::open(source, size.width, size.height, size.fps, number, move |event| {
            let _ = events.send_event(Event::Screen { number, event });
        });
        let framed = Arc::new(AtomicBool::new(false));
        let tap = {
            let (framed, on_buffer, proxy) = (Arc::clone(&framed), self.on_buffer(), proxy.clone());
            session.tap(screens::feed_depth(consumer, size.fps), move |buffer, captured| {
                if !framed.swap(true, Ordering::SeqCst) {
                    let _ = proxy.send_event(Event::Frame { number });
                }
                on_buffer(buffer, captured);
            })
        };
        let view = self.view.clone().map(|sink| session.view(move |frame| sink(frame)));
        self.open = Some(Open {
            tap,
            view,
            session,
            framed,
        });
        true
    }

    /// Starts or stops **View in preview**'s tap on the portal's open session and the ones
    /// opened later.
    fn set_view(&mut self, sink: Option<ViewSink>) {
        self.view = sink;
        if let Some(open) = &mut self.open {
            open.view = self
                .view
                .clone()
                .map(|sink| open.session.view(move |frame| sink(frame)));
        }
    }

    /// Closes the portal's session; a portal session `serial` still alive (not `ended`) is
    /// returned (the panel may keep it), else closed after the stream's descriptor.
    fn close(mut self, serial: Option<u64>, ended: bool) -> Option<OpenCast> {
        *self.sink() = Sink::default();
        if let Some(open) = self.open.take() {
            open.close();
        }
        match (self.stream.take(), self.cast.take(), serial) {
            (Some(stream), Some(cast), Some(serial)) if !ended => Some(OpenCast { serial, cast, stream }),
            (stream, cast, _) => {
                // The stream's descriptor after the session that reads it, then the portal session.
                drop(stream);
                if let Some(mut cast) = cast {
                    cast.close();
                }
                None
            }
        }
    }
}

/// The recording's and the live's handles.
#[derive(Default)]
pub struct Io {
    recording: Option<Handles>,
    live: Option<Handles>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("recording", &self.recording.is_some())
            .field("live", &self.live.is_some())
            .finish()
    }
}

impl Io {
    fn slot(&mut self, consumer: Consumer) -> &mut Option<Handles> {
        match consumer {
            Consumer::Recording => &mut self.recording,
            Consumer::Live => &mut self.live,
        }
    }

    fn get(&self, consumer: Consumer) -> Option<&Handles> {
        match consumer {
            Consumer::Recording => self.recording.as_ref(),
            Consumer::Live => self.live.as_ref(),
        }
    }

    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::Hold { consumer, hold } => {
                let hold = self.hold(shared, consumer, *hold, Instant::now());
                vec![Event::Held {
                    consumer,
                    hold: Box::new(hold),
                }]
            }
            Command::Reopen { consumer, mut hold } => {
                let key = hold.target.key();
                let opened = self.open(
                    shared.screens,
                    shared.sources,
                    consumer,
                    key.as_ref(),
                    hold.size(),
                    shared.proxy,
                );
                hold.number = opened.unwrap_or(hold.number);
                vec![Event::Held { consumer, hold }]
            }
            Command::Open { consumer, key, size } => self
                .open(
                    shared.screens,
                    shared.sources,
                    consumer,
                    key.as_ref(),
                    size,
                    shared.proxy,
                )
                .map(|number| Event::Opened { consumer, number })
                .into_iter()
                .collect(),
            Command::Feed { consumer, framed } => {
                if let Some(running) = shared.pipelines.get(consumer) {
                    self.feed(consumer, running.recorder(), framed);
                }
                Vec::new()
            }
            Command::Detach(consumer) => {
                self.detach(consumer);
                Vec::new()
            }
            Command::Release {
                consumer,
                key,
                serial,
                ended,
            } => {
                if let Some(open) = self.release(shared.screens, consumer, key.as_ref(), serial, ended) {
                    shared.casts.put(Panel::of(consumer), open);
                }
                Vec::new()
            }
            Command::View { consumer, key, on } => {
                let sink = on.then(|| crate::features::view::io::sink(shared.inbox));
                self.view(shared.screens, consumer, key.as_ref(), sink);
                Vec::new()
            }
        }
    }

    /// The hub's bookkeeping of `event` as it arrives (a session's `Playing`, loss and first
    /// frame, the window checks and missing screens of a tick), then what it reports of the
    /// consumers' sessions.
    pub fn intake(&self, event: Event, hub: &mut ScreenHub, holds: &Holds, now: Instant) -> Input {
        let mut report = Report::default();
        match &event {
            Event::Screen { number, event: screen } if hub.key_of(*number).is_some() => match screen {
                ScreenEvent::Playing { width, height, fps } => {
                    let size = screens::Size {
                        width: *width,
                        height: *height,
                        fps: *fps,
                    };
                    hub.playing(*number, size);
                }
                ScreenEvent::Limited => hub.limited(*number),
                ScreenEvent::Lost | ScreenEvent::Error(_) => {
                    report.took = true;
                    report.changes.extend(match screen {
                        ScreenEvent::Error(text) => {
                            log::warn!("screens: session {number}: {text}");
                            hub.lost(*number, now)
                        }
                        _ => hub.ended(*number, now),
                    });
                }
            },
            Event::Frame { number } => report.changes.extend(hub.first_frame(*number)),
            Event::Tick => report.changes = hub.tick(now),
            _ => {}
        }
        report.recording = self.probe(hub, holds, Consumer::Recording);
        report.live = self.probe(hub, holds, Consumer::Live);
        report.wake = hub.wake();
        Input { event, report }
    }

    /// What the hub's session is for `consumer`.
    fn probe(&self, hub: &ScreenHub, holds: &Holds, consumer: Consumer) -> Probe {
        let Some(hold) = holds.get(consumer) else {
            return Probe::default();
        };
        let key = hold.target.key();
        Probe {
            minimized: key
                .as_ref()
                .and_then(|key| hub.seen(key))
                .is_some_and(|seen| seen.window == WindowState::Minimized),
            alone: key.as_ref().is_none_or(|key| hub.alone(key, consumer)),
            capped: key
                .as_ref()
                .and_then(|key| hub.seen(key))
                .is_some_and(|seen| seen.capped),
            framed: self.framed(hub, consumer, key.as_ref()),
        }
    }

    /// Whether `consumer`'s source gave a frame: the hub's session `key`, or the portal's.
    pub fn framed(&self, hub: &ScreenHub, consumer: Consumer, key: Option<&Key>) -> bool {
        match key {
            Some(key) => hub.seen(key).is_some_and(|seen| seen.first_frame),
            None => self
                .get(consumer)
                .and_then(|handles| handles.open.as_ref())
                .is_some_and(|open| open.framed.load(Ordering::SeqCst)),
        }
    }

    /// `consumer` begins to hold `hold`'s source at `now`: a screen or window through the hub, which
    /// may give a session that is ready already; a portal cast from the panel's lent stream (its
    /// session opens now) or else restored from the hold's token. The hold with its session.
    fn hold(&mut self, shared: &mut Shared, consumer: Consumer, mut hold: Hold, now: Instant) -> Hold {
        *self.slot(consumer) = Some(Handles::new());
        match hold.target.clone() {
            Target::Screen(source) => {
                let acquired = self.acquire(shared.screens, consumer, &source, (hold.size(), hold.card), now);
                hold.acquired(acquired, now);
            }
            Target::Portal => match shared.casts.borrow(Panel::of(consumer)) {
                // The panel's Screen or window tab's stream: no second session.
                Some(open) => {
                    hold.cast_serial = Some(open.serial);
                    let stream = &open.stream;
                    let window = stream.kind == CastKind::Window;
                    let name = crate::features::recording::logic::cast_name(stream.kind, &stream.name);
                    hold.stream_from(name, window, (stream.width, stream.height), now);
                    self.take_cast(consumer, open);
                    let size = hold.size();
                    let opened = self.open(shared.screens, shared.sources, consumer, None, size, shared.proxy);
                    hold.number = opened.unwrap_or(hold.number);
                }
                None => {
                    let serial = shared.sources.next_number();
                    hold.cast_serial = Some(serial);
                    self.start_cast(consumer, hold.token.clone(), serial, shared.proxy);
                }
            },
        }
        hold
    }

    /// Adds `consumer` to the hub's session of `source` (opened at `size` on `card` when it has none), its
    /// feed tap with it.
    fn acquire(
        &self,
        hub: &mut ScreenHub,
        consumer: Consumer,
        source: &screens::Source,
        (size, card): (screens::Size, Option<i64>),
        now: Instant,
    ) -> Acquired {
        let acquired = hub.acquire(source, size, card, consumer, now);
        if let Some(handles) = self.get(consumer) {
            hub.tap(&source.key(), consumer, Slot::Feed, OnBuffer::Feed(handles.on_buffer()));
        }
        acquired
    }

    /// `consumer` takes the panel's portal session and its stream.
    fn take_cast(&mut self, consumer: Consumer, open: OpenCast) {
        if let Some(handles) = self.slot(consumer).as_mut() {
            handles.cast = Some(open.cast);
            handles.stream = Some(open.stream);
        }
    }

    /// Opens the portal for `consumer`, restoring the pick of `token`; its events carry `serial`.
    fn start_cast(&mut self, consumer: Consumer, token: String, serial: u64, proxy: &crate::core::Proxy) {
        let proxy = proxy.clone();
        let cast = ScreenCast::start(Some(token), move |event| {
            let _ = proxy.send_event(crate::core::Msg::Cast { serial, event });
        });
        if let Some(handles) = self.slot(consumer).as_mut() {
            handles.cast = Some(cast);
        }
    }

    /// Opens `consumer`'s session again at `size` with its taps: the hub's screen or window `key`,
    /// or a new session on the portal's stream. The session's number, when it opened.
    pub fn open(
        &mut self,
        hub: &mut ScreenHub,
        sources: &mut Hub<Sessions>,
        consumer: Consumer,
        key: Option<&Key>,
        size: screens::Size,
        proxy: &crate::core::Proxy,
    ) -> Option<u64> {
        let number = match key {
            Some(key) => hub.resize(key, size),
            None => {
                let number = sources.next_number();
                let handles = self.slot(consumer).as_mut()?;
                handles.open_portal(consumer, number, size, proxy).then_some(number)
            }
        };
        // The session closed was at another size.
        if let Some(handles) = self.get(consumer) {
            handles.sink().last = None;
        }
        number
    }

    /// What the portal reported to `consumer`, its stream kept.
    pub fn cast(&mut self, consumer: Consumer, event: CastEvent) -> CastNews {
        match event {
            CastEvent::Started { cast, token } => {
                log::info!(
                    "{}: the portal shares {:?} node {} ({}x{})",
                    consumer.name(),
                    cast.kind,
                    cast.node,
                    cast.width,
                    cast.height
                );
                let news = CastNews::Started {
                    name: crate::features::recording::logic::cast_name(cast.kind, &cast.name),
                    window: cast.kind == CastKind::Window,
                    size: (cast.width, cast.height),
                    token,
                };
                if let Some(handles) = self.slot(consumer).as_mut() {
                    handles.stream = Some(cast);
                }
                news
            }
            CastEvent::Cancelled => CastNews::Cancelled,
            CastEvent::Closed => CastNews::Closed,
            CastEvent::Unavailable => CastNews::Unavailable,
            CastEvent::Failed(text) => CastNews::Failed(text),
        }
    }

    /// Feeds `recorder`, just built for `consumer`: the session's tap pushes into its video from
    /// now on. A source that gave no frame yet (`framed` false: a window minimized at Start) begins
    /// with a black frame, pushed first so a frame arriving meanwhile comes after it (FR-013); any
    /// other begins with the last frame the source gave, the only one while it does not change.
    fn feed(&self, consumer: Consumer, recorder: &Recorder, framed: bool) {
        let Some(handles) = self.get(consumer) else {
            return;
        };
        if !framed {
            match recorder.push_blank() {
                Ok(()) => log::info!("{}: no frame yet; starting black", consumer.name()),
                Err(e) => log::warn!("{}: no black frame: {e}", consumer.name()),
            }
        }
        handles.sink().feed(recorder.video());
    }

    /// `consumer`'s session stops feeding its pipeline; it stays held (an Apply).
    fn detach(&self, consumer: Consumer) {
        if let Some(handles) = self.get(consumer) {
            handles.sink().video = None;
        }
    }

    /// Lets `consumer`'s source go: its tap stops pushing, it leaves the hub (`key`), and its
    /// portal session `serial`, still alive unless `ended`, is returned.
    fn release(
        &mut self,
        hub: &mut ScreenHub,
        consumer: Consumer,
        key: Option<&Key>,
        serial: Option<u64>,
        ended: bool,
    ) -> Option<OpenCast> {
        let handles = self.slot(consumer).take();
        if let Some(handles) = &handles {
            *handles.sink() = Sink::default();
        }
        if let Some(key) = key {
            hub.release(key, consumer);
        }
        handles?.close(serial, ended)
    }

    /// Starts or stops **View in preview** on `consumer`'s source: the hub's view tap on its
    /// session `key`, or the portal's.
    pub fn view(&mut self, hub: &mut ScreenHub, consumer: Consumer, key: Option<&Key>, sink: Option<ViewSink>) {
        match (key, sink) {
            (Some(key), Some(sink)) => {
                hub.tap(key, consumer, Slot::View, OnBuffer::View(sink));
            }
            (Some(key), None) => hub.untap(key, consumer, Slot::View),
            (None, sink) => {
                if let Some(handles) = self.slot(consumer).as_mut() {
                    handles.set_view(sink);
                }
            }
        }
    }

    /// The frames `consumer`'s feed tap dropped (a screen's across its reopens).
    pub fn tap_dropped(&self, hub: &ScreenHub, consumer: Consumer, key: Option<&Key>) -> u64 {
        match key {
            Some(key) => hub.tap_dropped(key, consumer, Slot::Feed),
            None => self
                .get(consumer)
                .and_then(|handles| handles.open.as_ref())
                .map_or(0, |open| open.tap.dropped()),
        }
    }

    /// Whether `consumer`'s portal session is open.
    pub fn portal_open(&self, consumer: Consumer) -> bool {
        self.get(consumer).is_some_and(|handles| handles.open.is_some())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use record::pipeline::InputMemory;

    use super::*;

    /// A still screen gives one frame, before the recorder exists: the recording starts with it.
    #[test]
    fn a_recording_of_a_still_screen_starts_with_the_frame_that_came_before_it() {
        gst::init().unwrap();
        let handles = Handles::new();
        let frame = gst::Buffer::from_slice(vec![128u8; 320 * 180 * 3 / 2]);
        handles.on_buffer()(frame, Instant::now());

        let folder = tempfile::tempdir().unwrap();
        let plan = record::pipeline::Plan {
            output: record::pipeline::Output::File(folder.path().join("still.mp4")),
            tracks: record::pipeline::Tracks::Separate,
            audio_kbps: record::pipeline::RECORDING_AUDIO_KBPS,
            width: 320,
            height: 180,
            fps: 30,
            input_size: None,
            input_format: capture::PixelFormat::Nv12,
            input_memory: InputMemory::System,
            input_range: capture::Range::Limited,
            input_matrix: None,
            encoder: record::encoders::Encoder::new(
                record::encoders::Codec::H264,
                "x264enc",
                record::encoders::Vendor::Software,
            ),
            bitrate_kbps: 1000,
            live: false,
            sources: Vec::new(),
        };
        let (sender, events) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let recorder = Recorder::start(plan, move |event| {
            let _ = sender.lock().unwrap().send(event);
        })
        .unwrap();
        handles.sink().feed(recorder.video());
        assert_eq!(
            events
                .recv_timeout(crate::features::recording::logic::START_LIMIT)
                .unwrap(),
            record::pipeline::RecordEvent::Started
        );
    }
}
