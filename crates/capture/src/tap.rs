//! Taps on a capture pipeline's tee (recording spec, research R1): a device's [`Session`] and a
//! [`ScreenSession`] hand their buffers to other consumers (the recording) through branches added
//! here, before the pipeline exists or while it plays.
//!
//! [`Session`]: crate::session::Session
//! [`ScreenSession`]: crate::screen::ScreenSession

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

use gst::prelude::*;

use crate::frame;

type BufferSink = dyn Fn(gst::Buffer, Instant) + Send + Sync;

/// A pipeline's branch point: the pipeline once built (its tee is named `tee`) and the taps not
/// dropped, attached when the pipeline is installed.
pub(crate) struct Taps {
    /// The session number, for the log.
    session: u64,
    /// The pipeline once built; `None` before and after.
    pipeline: Mutex<Option<gst::Pipeline>>,
    /// Locked after `pipeline`.
    branches: Mutex<Vec<Arc<Branch>>>,
    /// The last buffer that reached the tee, for the taps that begin with it; only where the owner
    /// hands them to [`Taps::keep`]. Locked after the others.
    last: Mutex<Option<gst::Buffer>>,
}

impl Taps {
    pub(crate) fn new(session: u64) -> Arc<Taps> {
        Arc::new(Taps {
            session,
            pipeline: Mutex::new(None),
            branches: Mutex::new(Vec::new()),
            last: Mutex::new(None),
        })
    }

    /// Installs a built pipeline, the taps asked for before joining it before it plays; false
    /// (nothing installed) when `closed()` says the owner closed meanwhile.
    pub(crate) fn install(&self, pipeline: &gst::Pipeline, closed: impl Fn() -> bool) -> bool {
        let Ok(mut slot) = self.pipeline.lock() else {
            return false;
        };
        if closed() {
            return false;
        }
        if let Ok(branches) = self.branches.lock() {
            for branch in branches.iter() {
                branch.attach(pipeline, self.session);
            }
        }
        *slot = Some(pipeline.clone());
        true
    }

    /// The pipeline, while installed.
    pub(crate) fn pipeline(&self) -> Option<gst::Pipeline> {
        self.pipeline.lock().ok().and_then(|p| p.clone())
    }

    /// Takes the pipeline out, to close it.
    pub(crate) fn take(&self) -> Option<gst::Pipeline> {
        let pipeline = self.pipeline.lock().ok().and_then(|mut p| p.take());
        if let Ok(mut last) = self.last.lock() {
            *last = None;
        }
        pipeline
    }

    /// Keeps a buffer about to pass the tee, from its streaming thread.
    pub(crate) fn keep(&self, buffer: &gst::Buffer) {
        if let Ok(mut last) = self.last.lock() {
            *last = Some(buffer.clone());
        }
    }

    /// Adds a branch after the tee: `queue leaky=downstream max-size-buffers=<depth> ! appsink`,
    /// whose buffers (the same `gst::Buffer`, no copy) reach `on_buffer` with their capture time
    /// on the branch's own streaming thread, so a slow consumer loses its own buffers (counted by
    /// [`Tap::dropped`]) and never slows the others. On a closed owner the tap gets nothing.
    pub(crate) fn add(
        self: &Arc<Self>,
        depth: u32,
        closed: bool,
        on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static,
    ) -> Tap {
        self.add_through(depth, &[], false, closed, on_buffer)
    }

    /// [`Taps::add`] with elements between the queue and the appsink, by factory name (the view's
    /// `d3d12download`, recording research R17): `queue ! <through…> ! appsink`. With `from_last`
    /// its first buffer is the last one kept ([`Taps::keep`]), timed now: a source that does not
    /// change gives no other.
    pub(crate) fn add_through(
        self: &Arc<Self>,
        depth: u32,
        through: &'static [&'static str],
        from_last: bool,
        closed: bool,
        on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static,
    ) -> Tap {
        let branch = Arc::new(Branch {
            depth: depth.max(1),
            through,
            on_buffer: Box::new(on_buffer),
            removed: AtomicBool::new(false),
            dropped: Arc::new(AtomicU64::new(0)),
            attached: Mutex::new(None),
        });
        if !closed
            && let Ok(pipeline) = self.pipeline.lock()
            && let Ok(mut branches) = self.branches.lock()
        {
            if let Some(pipeline) = pipeline.as_ref() {
                branch.attach(pipeline, self.session);
                // Held while pushing: a newer buffer waits in `keep` and follows this one.
                if from_last
                    && let Ok(last) = self.last.lock()
                    && let Some(last) = last.as_ref()
                {
                    branch.begin(pipeline, last.clone());
                }
            }
            branches.push(Arc::clone(&branch));
        }
        log::info!(
            "session {}: tap added (depth {}{})",
            self.session,
            branch.depth,
            if through.is_empty() {
                String::new()
            } else {
                format!(", through {}", through.join(" ! "))
            }
        );
        Tap {
            branch,
            taps: Arc::downgrade(self),
        }
    }
}

/// A tap's branch on a session's tee (research R1). Dropping it unlinks and removes the
/// branch; a callback that is running is waited for.
pub struct Tap {
    branch: Arc<Branch>,
    taps: Weak<Taps>,
}

impl Tap {
    /// Buffers its leaky queue dropped because the consumer was slow (the `[record]` line's
    /// `tapdrop`, contracts/stats.md).
    pub fn dropped(&self) -> u64 {
        self.branch.dropped.load(Ordering::Relaxed)
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.branch.removed.store(true, Ordering::SeqCst);
        // Under the owner's locks, so a pipeline being built does not attach it meanwhile.
        let attached = match self.taps.upgrade() {
            Some(taps) => {
                let _pipeline = taps.pipeline.lock();
                if let Ok(mut branches) = taps.branches.lock() {
                    branches.retain(|branch| !Arc::ptr_eq(branch, &self.branch));
                }
                self.branch.attached.lock().ok().and_then(|mut a| a.take())
            }
            None => self.branch.attached.lock().ok().and_then(|mut a| a.take()),
        };
        if let Some(attached) = attached {
            attached.detach();
        }
    }
}

/// What a tap shares with its branch's streaming thread.
struct Branch {
    depth: u32,
    /// Elements between the queue and the appsink.
    through: &'static [&'static str],
    on_buffer: Box<BufferSink>,
    /// Set by dropping the tap: no callback after it.
    removed: AtomicBool,
    dropped: Arc<AtomicU64>,
    attached: Mutex<Option<Attached>>,
}

/// A branch's elements in a pipeline.
struct Attached {
    pipeline: gst::Pipeline,
    tee_pad: gst::Pad,
    queue: gst::Element,
    /// The `through` elements.
    middle: Vec<gst::Element>,
    sink: gst::Element,
    session: u64,
}

impl Branch {
    /// Adds `queue ! appsink` to the pipeline and links it to a new tee pad, while the pipeline
    /// plays or before; a failure is logged and the tap gets nothing.
    fn attach(self: &Arc<Self>, pipeline: &gst::Pipeline, session: u64) {
        match self.build(pipeline, session) {
            Ok(attached) => {
                if let Ok(mut slot) = self.attached.lock() {
                    *slot = Some(attached);
                }
            }
            Err(text) => log::error!("session {session}: cannot add the tap: {text}"),
        }
    }

    /// Pushes `buffer` into the attached branch alone, timed now.
    fn begin(&self, pipeline: &gst::Pipeline, mut buffer: gst::Buffer) {
        let Ok(attached) = self.attached.lock() else {
            return;
        };
        let Some(attached) = attached.as_ref() else {
            return;
        };
        if let Some(now) = pipeline.current_running_time() {
            buffer.make_mut().set_pts(now);
        }
        if let Err(err) = attached.tee_pad.push(buffer) {
            log::warn!(
                "session {}: the tap did not begin with the last frame: {err}",
                attached.session
            );
        }
    }

    fn build(self: &Arc<Self>, pipeline: &gst::Pipeline, session: u64) -> Result<Attached, String> {
        let tee = pipeline.by_name("tee").ok_or("the pipeline has no tee")?;
        // Buffers only: a 4K frame is over the default 10 MB, which would hold one at most.
        let queue = gst::ElementFactory::make("queue")
            .property_from_str("leaky", "downstream")
            .property("max-size-buffers", self.depth)
            .property("max-size-bytes", 0u32)
            .property("max-size-time", 0u64)
            .build()
            .map_err(|_| "the GStreamer element queue is missing".to_string())?;
        // A leaky downstream queue signals `overrun` once per buffer it drops.
        let dropped = Arc::clone(&self.dropped);
        queue.connect("overrun", false, move |_| {
            dropped.fetch_add(1, Ordering::Relaxed);
            None
        });
        // `async=false`: a sink added to a playing pipeline must not ask it to preroll again.
        let sink = gst_app::AppSink::builder()
            .sync(false)
            .max_buffers(1)
            .drop(true)
            .async_(false)
            .build();
        let weak = Arc::downgrade(self);
        sink.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |sink| {
                    let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    let Some(branch) = weak.upgrade() else {
                        return Ok(gst::FlowSuccess::Ok);
                    };
                    if branch.removed.load(Ordering::SeqCst) {
                        return Ok(gst::FlowSuccess::Ok);
                    }
                    let Some(buffer) = sample.buffer_owned() else {
                        return Ok(gst::FlowSuccess::Ok);
                    };
                    let now = Instant::now();
                    let captured = match (sink.clock(), buffer.pts(), sink.base_time()) {
                        (Some(clock), Some(pts), Some(base)) => {
                            frame::captured_at(now, clock.time().nseconds(), pts.nseconds(), base.nseconds())
                        }
                        _ => now,
                    };
                    (branch.on_buffer)(buffer, captured);
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
        let sink: gst::Element = sink.upcast();
        let middle = self
            .through
            .iter()
            .map(|name| {
                gst::ElementFactory::make(name)
                    .build()
                    .map_err(|_| format!("the GStreamer element {name} is missing"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let chain: Vec<&gst::Element> = std::iter::once(&queue).chain(&middle).chain([&sink]).collect();
        pipeline
            .add_many(chain.iter().copied())
            .and_then(|()| gst::Element::link_many(chain.iter().copied()))
            .map_err(|e| format!("pipeline: {e}"))?;
        let added = (|| {
            for element in chain.iter().rev() {
                element.sync_state_with_parent().map_err(|e| e.to_string())?;
            }
            let tee_pad = tee.request_pad_simple("src_%u").ok_or("the tee gave no pad")?;
            // The tap takes any caps: linking it must not renegotiate the source.
            tee_pad.add_probe(gst::PadProbeType::EVENT_UPSTREAM, |_, info| match &info.data {
                Some(gst::PadProbeData::Event(event)) if event.type_() == gst::EventType::Reconfigure => {
                    gst::PadProbeReturn::Drop
                }
                _ => gst::PadProbeReturn::Ok,
            });
            let queue_pad = queue.static_pad("sink").ok_or("the queue has no sink pad")?;
            if let Err(err) = tee_pad.link(&queue_pad) {
                tee.release_request_pad(&tee_pad);
                return Err(format!("cannot link the tee: {err}"));
            }
            Ok(tee_pad)
        })();
        match added {
            Ok(tee_pad) => {
                log::info!("session {session}: tap linked ({})", tee_pad.name());
                Ok(Attached {
                    pipeline: pipeline.clone(),
                    tee_pad,
                    queue,
                    middle,
                    sink,
                    session,
                })
            }
            Err(text) => {
                for element in &chain {
                    let _ = element.set_state(gst::State::Null);
                }
                let _ = pipeline.remove_many(chain.iter().copied());
                Err(text)
            }
        }
    }
}

/// How long removing a tap waits for the tee's pad to be idle (it is unless a buffer is being
/// pushed, which takes far less).
const IDLE_WITHIN: Duration = Duration::from_secs(1);

impl Attached {
    /// Unlinks the branch when the tee's pad is idle, then stops and removes its elements; the
    /// other branches keep flowing.
    fn detach(self) {
        let (done, idle) = mpsc::sync_channel(1);
        self.tee_pad.add_probe(gst::PadProbeType::IDLE, move |pad, _| {
            if let Some(peer) = pad.peer() {
                let _ = pad.unlink(&peer);
            }
            if let Some(tee) = pad.parent_element() {
                tee.release_request_pad(pad);
            }
            let _ = done.try_send(());
            gst::PadProbeReturn::Remove
        });
        if idle.recv_timeout(IDLE_WITHIN).is_err() {
            log::warn!("session {}: the tap's pad never went idle", self.session);
        }
        let chain: Vec<&gst::Element> = std::iter::once(&self.queue)
            .chain(&self.middle)
            .chain([&self.sink])
            .collect();
        for element in chain.iter().rev() {
            let _ = element.set_state(gst::State::Null);
        }
        let _ = self.pipeline.remove_many(chain.iter().copied());
        log::info!("session {}: tap removed", self.session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    #[test]
    fn a_tap_begins_with_the_last_buffer_only_when_asked() {
        gst::init().unwrap();
        let pipeline = gst::parse::launch(
            "appsrc name=in is-live=true format=time caps=video/x-raw,format=GRAY8,width=4,height=4,framerate=0/1 \
             ! tee name=tee allow-not-linked=true",
        )
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
        let source = pipeline.by_name("in").unwrap().downcast::<gst_app::AppSrc>().unwrap();
        let taps = Taps::new(0);
        let tee = pipeline.by_name("tee").unwrap();
        let (weak, kept) = (Arc::downgrade(&taps), mpsc::sync_channel(4));
        tee.static_pad("sink")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, info| {
                if let (Some(gst::PadProbeData::Buffer(buffer)), Some(taps)) = (&info.data, weak.upgrade()) {
                    taps.keep(buffer);
                    let _ = kept.0.try_send(());
                }
                gst::PadProbeReturn::Ok
            });
        assert!(taps.install(&pipeline, || false));
        pipeline.set_state(gst::State::Playing).unwrap();
        let push = |value: u8| {
            let mut buffer = gst::Buffer::from_slice([value; 16]);
            buffer.get_mut().unwrap().set_pts(gst::ClockTime::ZERO);
            source.push_buffer(buffer).unwrap();
            kept.1.recv_timeout(WAIT).unwrap();
        };
        push(7);
        std::thread::sleep(Duration::from_millis(300));

        let tap = |from_last| {
            let (sender, buffers) = mpsc::sync_channel(4);
            let tap = taps.add_through(1, &[], from_last, false, move |buffer, captured| {
                let _ = sender.try_send((buffer.map_readable().unwrap()[0], captured));
            });
            (tap, buffers)
        };
        let asked = Instant::now();
        let (_plain, plain) = tap(false);
        let (_first, first) = tap(true);
        let (value, captured) = first.recv_timeout(WAIT).unwrap();
        assert_eq!(value, 7);
        // Timed when the tap began, not when the source gave it.
        assert!(captured + Duration::from_millis(100) > asked, "{:?}", asked - captured);
        assert!(plain.recv_timeout(Duration::from_millis(200)).is_err());
        // Then the new ones, for both.
        push(9);
        assert_eq!(first.recv_timeout(WAIT).unwrap().0, 9);
        assert_eq!(plain.recv_timeout(WAIT).unwrap().0, 9);

        drop(taps.take());
        pipeline.set_state(gst::State::Null).unwrap();
        assert!(taps.last.lock().unwrap().is_none());
    }
}
