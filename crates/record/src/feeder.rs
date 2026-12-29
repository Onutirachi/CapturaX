//! The video feeder (recording research R8, direct link research R21 "The feeder on grid
//! deadlines"): one frame in every slot of the output's grid, as OBS and Sunshine give by
//! construction. Each slot has a window of one interval, centred on the source's phase when the
//! source runs at the output's rate, and a deadline at the window's end plus the source's arrival
//! delay and, for a file, [`FILE_TOLERANCE`]. The first frame of a window goes out at once, after
//! the last frame is sent again in every earlier slot still empty; a later frame in a window
//! already sent is dropped (a source faster than the output); at a slot's deadline with nothing
//! sent the last frame goes out again; a frame that comes after its slot was repeated is held for
//! the next slot. The first frame also fills every slot from zero (recording research R4).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gst::prelude::*;

use crate::overload::Frames;

/// What the feeder did, for the SC-002 log: new frames sent, repeats of the last one, and
/// frames dropped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub pushed: u64,
    pub repeated: u64,
    pub dropped: u64,
}

/// The picture a slot gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The frame that just arrived.
    Current,
    /// The frame held after it came too late for its own slot.
    Held,
    /// The last frame sent, again.
    Last,
}

/// What became of a frame that arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// Sent in its slot (the sends end with it).
    Sent,
    /// Kept for the next slot: its own slot was already repeated.
    Held,
    /// Dropped: its slot already has a newer or an earlier real frame.
    Dropped,
}

/// The longest arrival delay a deadline waits for.
const MAX_DELAY: f64 = 100e6;
/// How fast the arrival delay estimate comes down, in ns per ns of source time (2 ms a second).
const DELAY_DECAY: f64 = 0.002;
/// A deadline's margin over the arrival delay.
const MARGIN: f64 = 1e6;
/// How much later than the source's usual delay a frame may reach a file recording and still get
/// its own slot (reliability FR-008). A live has none: it would add to its delay (FR-009).
pub const FILE_TOLERANCE: Duration = Duration::from_millis(100);
/// How much of a frame's distance from its window's centre moves the phase.
const PHASE_GAIN: f64 = 0.05;

/// The feeder's decisions, without buffers or threads. Times are nanoseconds of the recording's
/// running time (research R2: `captured − recording start`).
#[derive(Debug, Clone)]
pub struct Pacer {
    fps: u64,
    /// One interval, in ns.
    period: f64,
    /// The next slot to send; nothing is sent before the first frame.
    next: Option<u64>,
    /// Whether the last slot sent got a repeat.
    repeated_last: bool,
    /// Whether a late frame is held for slot `next`.
    held: bool,
    /// The windows' centre relative to the slots' times, in ns (kept within about half an
    /// interval, with hysteresis: see [`Pacer::wrap`]).
    phase: f64,
    /// The source's arrival delay (`arrival − pts`), the largest seen lately.
    delay: f64,
    /// How much longer than that a deadline waits, in ns.
    tolerance: f64,
    /// The last frame's pts.
    previous: Option<u64>,
    /// The end, once [`Pacer::stop`] marked it.
    end: Option<End>,
    counts: Counts,
}

/// The end of a recording being stopped (reliability research R4), in ns of its running time.
#[derive(Debug, Clone, Copy)]
struct End {
    /// The moment of Stop: only frames captured by then are in the recording.
    at: u64,
    /// When the wait for them ends.
    limit: u64,
    /// A frame captured after `at` came: the source gives them in order, so none before it is left.
    passed: bool,
}

impl Pacer {
    /// `tolerance`: [`FILE_TOLERANCE`] for a file, zero for a live.
    pub fn new(fps: u32, tolerance: Duration) -> Self {
        let fps = u64::from(fps.max(1));
        Self {
            fps,
            period: 1e9 / fps as f64,
            next: None,
            repeated_last: false,
            held: false,
            phase: 0.0,
            delay: 0.0,
            tolerance: tolerance.as_nanos() as f64,
            previous: None,
            end: None,
            counts: Counts::default(),
        }
    }

    /// The time of output slot `slot`, exact (`slot × 10⁹ / fps`), so whole tenths of a second
    /// fall on slots (the live's 100 ms chunks).
    pub fn time_of(&self, slot: u64) -> u64 {
        slot * 1_000_000_000 / self.fps
    }

    /// Slot `slot`'s length: the time to the next slot.
    pub fn duration_of(&self, slot: u64) -> u64 {
        self.time_of(slot + 1) - self.time_of(slot)
    }

    /// The slot whose window holds `pts`.
    fn slot_of(&self, pts: u64) -> u64 {
        ((pts as f64 - self.phase) / self.period).round().max(0.0) as u64
    }

    /// When slot `slot` gets a repeat if nothing came: its window's end plus the arrival
    /// delay and the tolerance.
    fn deadline_of(&self, slot: u64) -> u64 {
        let end = self.time_of(slot) as f64 + self.phase + self.period / 2.0;
        (end + self.delay + MARGIN + self.tolerance).max(0.0) as u64
    }

    /// When the timer must next call [`Pacer::tick`]; None before the first frame.
    pub fn next_deadline(&self) -> Option<u64> {
        let deadline = self.next.map(|slot| self.deadline_of(slot));
        let limit = self.end.map(|end| end.limit);
        deadline.into_iter().chain(limit).min()
    }

    /// Marks the end at `now`: frames captured by then may still come, for at most the tolerance
    /// (not at all in a live). [`Pacer::ended`] tells when to [`Pacer::finish`].
    pub fn stop(&mut self, now: u64) {
        self.end.get_or_insert(End {
            at: now,
            limit: now + self.tolerance as u64,
            passed: false,
        });
    }

    /// Whether a stopped recording has nothing left to wait for at `now`: the slot of the end's own
    /// moment was sent, a frame captured after the end came, or the wait is over.
    pub fn ended(&self, now: u64) -> bool {
        self.end.is_some_and(|end| {
            end.passed || now >= end.limit || self.next.is_some_and(|next| next > self.slot_of(end.at))
        })
    }

    /// The slots still empty up to the end: those whose frame was due by then.
    pub fn finish(&mut self) -> Vec<(u64, Pick)> {
        let mut sends = Vec::new();
        if let (Some(end), Some(next)) = (self.end, self.next) {
            let due = |slot: u64| self.time_of(slot) as f64 + self.phase <= end.at as f64;
            let empty: Vec<u64> = (next..).take_while(|&slot| due(slot)).collect();
            for slot in empty {
                sends.push((slot, self.take_held()));
                self.next = Some(slot + 1);
            }
        }
        if std::mem::take(&mut self.held) {
            self.counts.dropped += 1;
        }
        sends
    }

    /// Keeps the phase within half an interval plus an eighth: past it, the windows move one
    /// interval (one repeat or one drop as a source a little slower or faster than the output
    /// drifts across a slot), and the hysteresis keeps jitter from moving them back and forth.
    fn wrap(&mut self) {
        let limit = self.period * 5.0 / 8.0;
        if self.phase > limit {
            self.phase -= self.period;
        } else if self.phase < -limit {
            self.phase += self.period;
        }
    }

    /// Learns the arrival delay and, for a source at the output's rate, its phase.
    fn learn(&mut self, pts: u64, now: u64) {
        let late = now.saturating_sub(pts) as f64;
        let decayed = match self.previous {
            Some(previous) => self.delay - DELAY_DECAY * pts.saturating_sub(previous) as f64,
            None => 0.0,
        };
        self.delay = late.max(decayed).min(MAX_DELAY);
        match self.previous {
            // The first frame: the windows centre on it.
            None => {
                let nearest = (pts as f64 / self.period).round();
                self.phase = pts as f64 - nearest * self.period;
            }
            // One interval after the last frame (within a quarter): follow the source.
            Some(previous) => {
                let spacing = pts.saturating_sub(previous) as f64;
                if (spacing - self.period).abs() <= self.period / 4.0 {
                    let centre = self.time_of(self.slot_of(pts)) as f64 + self.phase;
                    self.phase += PHASE_GAIN * (pts as f64 - centre);
                    self.wrap();
                }
            }
        }
        self.previous = Some(pts);
    }

    /// A source frame stamped `pts` arrived at `now`: the slots to send now, in order, and what
    /// became of the frame. One captured after the end is not part of the recording, nor counted.
    pub fn frame(&mut self, pts: u64, now: u64) -> (Vec<(u64, Pick)>, Fate) {
        if let Some(end) = &mut self.end
            && pts > end.at
        {
            end.passed = true;
            return (Vec::new(), Fate::Dropped);
        }
        self.learn(pts, now);
        let slot = self.slot_of(pts);
        let Some(next) = self.next else {
            // The first frame fills every slot from zero, then its own.
            self.counts.repeated += slot;
            self.counts.pushed += 1;
            self.next = Some(slot + 1);
            self.repeated_last = false;
            let sends = (0..=slot).map(|slot| (slot, Pick::Current)).collect();
            return (sends, Fate::Sent);
        };
        if slot < next {
            if self.repeated_last {
                if self.held {
                    self.counts.dropped += 1;
                }
                self.held = true;
                return (Vec::new(), Fate::Held);
            }
            self.counts.dropped += 1;
            return (Vec::new(), Fate::Dropped);
        }
        let mut sends = Vec::with_capacity((slot - next + 1) as usize);
        for empty in next..slot {
            sends.push((empty, self.take_held()));
        }
        if self.held {
            // Its own frame replaces the one held for this slot.
            self.held = false;
            self.counts.dropped += 1;
        }
        sends.push((slot, Pick::Current));
        self.counts.pushed += 1;
        self.next = Some(slot + 1);
        self.repeated_last = false;
        (sends, Fate::Sent)
    }

    /// The picture for an empty slot: the held frame if any, else a repeat.
    fn take_held(&mut self) -> Pick {
        if std::mem::take(&mut self.held) {
            self.counts.pushed += 1;
            self.repeated_last = false;
            Pick::Held
        } else {
            self.counts.repeated += 1;
            self.repeated_last = true;
            Pick::Last
        }
    }

    /// The timer at `now`: every slot whose deadline passed with nothing sent, in order.
    pub fn tick(&mut self, now: u64) -> Vec<(u64, Pick)> {
        let mut sends = Vec::new();
        while let Some(next) = self.next {
            if self.deadline_of(next) > now {
                break;
            }
            sends.push((next, self.take_held()));
            self.next = Some(next + 1);
        }
        sends
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }
}

struct State {
    pacer: Pacer,
    last: Option<gst::Buffer>,
    held: Option<gst::Buffer>,
    /// Set by [`Feeder::halt`] and at the end of the stream: nothing more is pushed.
    halted: bool,
}

impl State {
    fn halt(&mut self) {
        self.halted = true;
        self.last = None;
        self.held = None;
    }

    /// Ends the stream if the recording was stopped and has nothing left to wait for at `now`.
    fn end_if_due(&mut self, queue: &Queue, now: u64) {
        if self.halted || !self.pacer.ended(now) {
            return;
        }
        let sends = self.pacer.finish();
        self.send_all(queue, &sends, None);
        self.halt();
        if let Err(e) = queue.source.end_of_stream() {
            log::debug!("feeder: end of stream refused: {e:?}");
        }
    }

    /// Sends `sends` into `queue`; `current` is the frame that just arrived, if any.
    fn send_all(&mut self, queue: &Queue, sends: &[(u64, Pick)], current: Option<&gst::Buffer>) {
        for &(slot, pick) in sends {
            let buffer = match pick {
                Pick::Current => current.cloned(),
                Pick::Held => self.held.take(),
                Pick::Last => self.last.clone(),
            };
            let Some(buffer) = buffer else {
                continue;
            };
            if pick != Pick::Last {
                self.last = Some(buffer.clone());
            }
            queue.send(buffer, self.pacer.time_of(slot), self.pacer.duration_of(slot));
        }
    }
}

/// The video input's `appsrc`, with a count of its own of the frames that went in and out: `appsrc`
/// has its own only since GStreamer 1.28 (`in`, `dropped`), and asking an older one for it panics.
#[derive(Debug, Clone)]
pub struct Queue {
    source: gst_app::AppSrc,
    pushed: Arc<AtomicU64>,
    left: Arc<AtomicU64>,
    filled: Arc<Filled>,
}

/// The slots before the first frame's own, sent with it (recording research R4). The ones dropped for want
/// of room only make the video start later: no sign of a slow encoder.
#[derive(Debug, Default)]
struct Filled {
    count: AtomicU64,
    /// The time of the first frame's own slot.
    end: AtomicU64,
    /// How many of them went out.
    left: AtomicU64,
}

impl Queue {
    pub fn new(source: gst_app::AppSrc) -> Queue {
        let left = Arc::new(AtomicU64::new(0));
        let filled = Arc::new(Filled::default());
        let (counted, counted_filled) = (left.clone(), filled.clone());
        let pad = source.static_pad("src").expect("an appsrc has a src pad");
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            let pts = info.buffer().and_then(|buffer| buffer.pts());
            if pts.is_some_and(|pts| pts.nseconds() < counted_filled.end.load(Ordering::SeqCst)) {
                counted_filled.left.fetch_add(1, Ordering::SeqCst);
            }
            counted.fetch_add(1, Ordering::SeqCst);
            gst::PadProbeReturn::Ok
        });
        Queue {
            source,
            pushed: Arc::default(),
            left,
            filled,
        }
    }

    pub fn source(&self) -> &gst_app::AppSrc {
        &self.source
    }

    /// The frames waiting.
    pub fn waiting(&self) -> u64 {
        self.source.property("current-level-buffers")
    }

    /// The frames given so far, and the lost ones: neither out nor waiting. A frame leaves the queue
    /// unused only when the encoder is too slow, or when it filled a slot before the first frame, which does
    /// not count as lost. One on its way out may count as lost for a moment.
    pub fn frames(&self) -> Frames {
        // In this order, a frame that moves meanwhile is not taken for a lost one.
        let pushed = self.pushed.load(Ordering::SeqCst);
        let waiting = self.waiting();
        let left = self.left.load(Ordering::SeqCst);
        // Neither out: dropped, as the oldest are, or waiting still.
        let filled = self.filled.count.load(Ordering::SeqCst) - self.filled.left.load(Ordering::SeqCst);
        Frames {
            pushed,
            lost: pushed.saturating_sub(waiting + left + filled),
        }
    }

    /// The next `count` frames, up to `end`, fill the slots before the first one's own.
    fn fill(&self, count: u64, end: u64) {
        self.filled.count.store(count, Ordering::SeqCst);
        self.filled.end.store(end, Ordering::SeqCst);
    }

    /// Pushes `buffer` stamped `pts` (a shallow copy when it is shared: the memory is not copied).
    fn send(&self, mut buffer: gst::Buffer, pts: u64, duration: u64) {
        {
            let buffer = buffer.make_mut();
            buffer.set_pts(gst::ClockTime::from_nseconds(pts));
            buffer.set_dts(gst::ClockTime::NONE);
            buffer.set_duration(gst::ClockTime::from_nseconds(duration));
        }
        match self.source.push_buffer(buffer) {
            Ok(_) => {
                self.pushed.fetch_add(1, Ordering::SeqCst);
            }
            Err(e) => log::debug!("feeder: push refused: {e:?}"),
        }
    }
}

/// Where a [`Feeder`] takes "now" from.
#[derive(Debug, Clone, Copy)]
pub enum Time {
    /// The monotonic clock; a timer thread sends the repeats at their deadlines.
    Real,
    /// Each frame arrives `delay` after its capture, whenever it is really pushed, and the slots
    /// whose deadline passed by then are repeated before it; no timer thread runs. The result
    /// does not depend on the machine's speed (reliability research R5).
    #[cfg(feature = "test-support")]
    Simulated { delay: Duration },
}

/// Feeds an `appsrc` from source frames through a [`Pacer`]; a timer thread sleeps to the next
/// deadline and sends the repeats. Stops when dropped.
pub struct Feeder {
    state: Arc<Mutex<State>>,
    queue: Queue,
    start: Instant,
    time: Time,
    /// Wakes the timer when the end is marked; closed, it ends the thread.
    wake: Option<mpsc::Sender<()>>,
    timer: Option<JoinHandle<()>>,
}

impl Feeder {
    /// A feeder at `fps` into `queue`; `tolerance` as in [`Pacer::new`]; `start` is the
    /// recording's time zero.
    pub fn new(queue: Queue, fps: u32, tolerance: Duration, start: Instant, time: Time) -> Feeder {
        let state = Arc::new(Mutex::new(State {
            pacer: Pacer::new(fps, tolerance),
            last: None,
            held: None,
            halted: false,
        }));
        let (wake, timer) = match time {
            Time::Real => {
                let (wake, woken) = mpsc::channel::<()>();
                (Some(wake), Self::timer(&state, &queue, fps, start, woken))
            }
            #[cfg(feature = "test-support")]
            Time::Simulated { .. } => (None, None),
        };
        Feeder {
            state,
            queue,
            start,
            time,
            wake,
            timer,
        }
    }

    /// The timer thread: repeats at the deadlines, and ends the stream when a stopped recording has
    /// waited enough, until `woken` closes.
    fn timer(
        state: &Arc<Mutex<State>>,
        queue: &Queue,
        fps: u32,
        start: Instant,
        woken: mpsc::Receiver<()>,
    ) -> Option<JoinHandle<()>> {
        let (state, queue) = (state.clone(), queue.clone());
        let period = Duration::from_nanos(1_000_000_000 / u64::from(fps.max(1)));
        std::thread::Builder::new()
            .name("record-feeder".into())
            .spawn(move || {
                let mut wait = period;
                while !matches!(woken.recv_timeout(wait), Err(RecvTimeoutError::Disconnected)) {
                    let now = elapsed_ns(start, Instant::now());
                    let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
                    // Before the repeats: a late wake must not repeat past the end.
                    state.end_if_due(&queue, now);
                    if state.halted {
                        break;
                    }
                    let sends = state.pacer.tick(now);
                    state.send_all(&queue, &sends, None);
                    // Sleep to the next deadline; at most one interval, as the deadline
                    // moves with the source's phase and delay.
                    wait = state
                        .pacer
                        .next_deadline()
                        .map(|deadline| Duration::from_nanos(deadline.saturating_sub(now)))
                        .unwrap_or(period)
                        .clamp(Duration::from_micros(200), period);
                }
            })
            .map_err(|e| log::error!("feeder: no timer thread: {e}"))
            .ok()
    }

    /// A source frame captured at `captured`.
    pub fn push(&self, buffer: gst::Buffer, captured: Instant) {
        let pts = elapsed_ns(self.start, captured);
        let now = match self.time {
            Time::Real => elapsed_ns(self.start, Instant::now()),
            #[cfg(feature = "test-support")]
            Time::Simulated { delay } => pts + delay.as_nanos() as u64,
        };
        self.arrive(buffer, pts, now);
    }

    /// [`push`](Self::push) on simulated time, for a frame with its own arrival instead of the fixed
    /// delay. Arrivals never go back.
    #[cfg(feature = "test-support")]
    pub fn push_arriving(&self, buffer: gst::Buffer, captured: Instant, arrival: Instant) {
        debug_assert!(matches!(self.time, Time::Simulated { .. }), "only on simulated time");
        self.arrive(
            buffer,
            elapsed_ns(self.start, captured),
            elapsed_ns(self.start, arrival),
        );
    }

    /// A source frame stamped `pts` reached the feeder at `now`.
    fn arrive(&self, buffer: gst::Buffer, pts: u64, now: u64) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.halted {
            return;
        }
        #[cfg(feature = "test-support")]
        if let Time::Simulated { .. } = self.time {
            let repeats = state.pacer.tick(now);
            state.send_all(&self.queue, &repeats, None);
        }
        let is_first = state.pacer.next.is_none();
        let (sends, fate) = state.pacer.frame(pts, now);
        if let Some(&(own, _)) = sends.last().filter(|_| is_first) {
            self.queue.fill(own, state.pacer.time_of(own));
        }
        // Pushed under the lock so the timer's repeats keep their order.
        state.send_all(&self.queue, &sends, Some(&buffer));
        if fate == Fate::Held {
            state.held = Some(buffer);
        }
        state.end_if_due(&self.queue, now);
    }

    /// Ends the recording now: the frames captured by this moment that are still on their way are
    /// waited for, for at most the tolerance, then the slots up to it are filled and the end of
    /// stream follows, from the thread that sees it is time. Does not block.
    pub fn stop(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = match self.time {
            Time::Real => elapsed_ns(self.start, Instant::now()),
            // Every frame pushed has arrived and no other is on its way: the last one is the end.
            #[cfg(feature = "test-support")]
            Time::Simulated { .. } => state.pacer.previous.unwrap_or(0),
        };
        state.pacer.stop(now);
        // Without a timer nothing would end the wait.
        let at = if self.timer.is_some() { now } else { u64::MAX };
        state.end_if_due(&self.queue, at);
        drop(state);
        if let Some(wake) = &self.wake {
            // Closed when the thread already ended.
            let _ = wake.send(());
        }
    }

    /// Stops pushing at once, without an end of stream: frames and repeats after this are ignored.
    pub fn halt(&self) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).halt();
    }

    pub fn counts(&self) -> Counts {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).pacer.counts()
    }
}

impl Drop for Feeder {
    fn drop(&mut self) {
        self.wake.take();
        if let Some(timer) = self.timer.take() {
            let _ = timer.join();
        }
    }
}

fn elapsed_ns(start: Instant, at: Instant) -> u64 {
    at.saturating_duration_since(start).as_nanos() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;
    const S: u64 = 1_000_000_000;

    /// A small deterministic random source.
    struct Random(u64);

    impl Random {
        fn below(&mut self, bound: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            if bound == 0 { 0 } else { (self.0 >> 33) % bound }
        }
    }

    /// A source frame: its pts and when it reaches the feeder.
    #[derive(Clone, Copy)]
    struct Frame {
        pts: u64,
        arrival: u64,
    }

    /// Frames at `fps` (a fraction: `num / den`) for `seconds`, starting `offset` ns after zero,
    /// reaching the feeder `latency` ns after their pts plus up to `jitter` ns; none in `gap`.
    fn frames(num: u64, den: u64, seconds: f64, offset: u64, latency: u64, jitter: u64, gap: (u64, u64)) -> Vec<Frame> {
        let mut random = Random(7);
        let count = (seconds * num as f64 / den as f64) as u64;
        (0..count)
            .map(|index| offset + index * den * S / num)
            .filter(|pts| !(gap.0..gap.1).contains(pts))
            .map(|pts| Frame {
                pts,
                arrival: pts + latency + random.below(jitter),
            })
            .collect()
    }

    /// What a run sent.
    struct Run {
        /// Every slot sent, in order.
        slots: Vec<u64>,
        /// The slots that got a new frame, with that frame's pts.
        real: Vec<(u64, u64)>,
        counts: Counts,
        pacer: Pacer,
    }

    impl Run {
        /// Every slot from zero sent exactly once, in order.
        fn every_slot_once(&self) -> bool {
            self.slots.iter().enumerate().all(|(index, &slot)| slot == index as u64)
        }

        /// The mean of `stamp − pts` over the new frames sent, in ns.
        fn mean_error(&self) -> f64 {
            let sum: f64 = self
                .real
                .iter()
                .map(|&(slot, pts)| self.pacer.time_of(slot) as f64 - pts as f64)
                .sum();
            sum / self.real.len() as f64
        }

        /// The largest `|stamp − pts|` over the new frames sent, in ns.
        fn max_error(&self) -> f64 {
            self.real
                .iter()
                .map(|&(slot, pts)| (self.pacer.time_of(slot) as f64 - pts as f64).abs())
                .fold(0.0, f64::max)
        }
    }

    /// Feeds `frames` to a pacer at `fps`; the timer wakes at each deadline plus up to
    /// `timer_late` ns.
    fn run(fps: u32, frames: &[Frame], timer_late: u64) -> Run {
        run_with(Duration::ZERO, fps, frames, timer_late)
    }

    /// [`run`] with a tolerance.
    fn run_with(tolerance: Duration, fps: u32, frames: &[Frame], timer_late: u64) -> Run {
        let mut pacer = Pacer::new(fps, tolerance);
        let mut random = Random(11);
        let mut slots = Vec::new();
        let mut real = Vec::new();
        let mut held = None;
        let mut take = |sends: Vec<(u64, Pick)>, current: Option<u64>, held: &mut Option<u64>| {
            for (slot, pick) in sends {
                slots.push(slot);
                match pick {
                    Pick::Current => real.push((slot, current.unwrap())),
                    Pick::Held => real.push((slot, held.take().unwrap())),
                    Pick::Last => {}
                }
            }
        };
        let mut wake = None;
        let end = frames.last().map_or(0, |frame| frame.arrival);
        let mut index = 0;
        loop {
            if wake.is_none() {
                wake = pacer
                    .next_deadline()
                    .map(|deadline| deadline + random.below(timer_late));
            }
            let frame = frames.get(index);
            match (frame, wake) {
                (Some(frame), Some(at)) if at < frame.arrival => {
                    take(pacer.tick(at), None, &mut held);
                    wake = None;
                }
                (Some(frame), _) => {
                    let (sends, fate) = pacer.frame(frame.pts, frame.arrival);
                    take(sends, Some(frame.pts), &mut held);
                    if fate == Fate::Held {
                        held = Some(frame.pts);
                    }
                    index += 1;
                    // The deadline may have moved with the phase or the delay.
                    wake = None;
                }
                (None, Some(at)) if at <= end => {
                    take(pacer.tick(at), None, &mut held);
                    wake = None;
                }
                _ => break,
            }
        }
        Run {
            slots,
            real,
            counts: pacer.counts(),
            pacer,
        }
    }

    fn period(fps: u32) -> f64 {
        1e9 / fps as f64
    }

    #[test]
    fn sixty_in_sixty_out() {
        let run = run(60, &frames(60, 1, 2.0, 0, MS, 0, (0, 0)), 0);
        assert!(run.every_slot_once());
        assert_eq!(
            (run.counts.pushed, run.counts.repeated, run.counts.dropped),
            (120, 0, 0)
        );
        assert!(run.max_error() < 1.0);
    }

    #[test]
    fn a_late_source_is_not_repeated() {
        // 20 ms from capture to the feeder: the deadlines wait for it.
        let run = run(60, &frames(60, 1, 2.0, 3 * MS, 20 * MS, 0, (0, 0)), 0);
        assert!(run.every_slot_once());
        assert_eq!((run.counts.repeated, run.counts.dropped), (0, 0));
    }

    #[test]
    fn a_faster_source_gives_one_frame_per_slot_near_its_capture() {
        // 120 → 60, 144 → 60, 60 → 30, 240 → 144: the earliest frame of each window, never a
        // slot late (the R21 "next slot" rule stamped them one output frame late).
        for (source, output) in [(120, 60), (144, 60), (60, 30), (240, 144)] {
            let run = run(output, &frames(source, 1, 10.0, 2 * MS, MS, 500_000, (0, 0)), 2 * MS);
            assert!(run.every_slot_once(), "{source} → {output}");
            assert_eq!(run.counts.repeated, 0, "{source} → {output}");
            let mean = run.mean_error();
            assert!(mean.abs() < period(output) / 3.0, "{source} → {output}: mean {mean}");
            assert!(run.max_error() < period(output) * 0.75, "{source} → {output}");
        }
    }

    #[test]
    fn a_video_on_a_144_hz_screen_fills_every_slot_once() {
        // T051: a 60 fps video on a 143.98 Hz screen: a new picture every 2 or 3 refreshes; the
        // timer wakes up to 2 ms late.
        let screen = frames(14398, 100, 10.0, MS, MS / 2, MS, (0, 0));
        let mut last = None;
        let pictures: Vec<Frame> = screen
            .into_iter()
            .filter(|frame| {
                let picture = frame.pts * 60 / S;
                let new = last != Some(picture);
                last = Some(picture);
                new
            })
            .collect();
        let run = run(144, &pictures, 2 * MS);
        assert!(run.every_slot_once());
        assert_eq!(run.counts.dropped, 0);
        assert_eq!(run.counts.pushed, pictures.len() as u64);
        assert!(run.mean_error().abs() < period(144) / 3.0);
    }

    #[test]
    fn a_screen_at_the_outputs_rate_loses_no_picture() {
        // A 143.98 Hz screen into 144, with capture jitter: every picture sent, none repeated
        // (the phase drifts by a fifth of a slot in 10 s, no wrap).
        let mut random = Random(3);
        let pictures: Vec<Frame> = frames(14398, 100, 10.0, MS, 2 * MS, 0, (0, 0))
            .into_iter()
            .map(|frame| {
                let jitter = random.below(600_000);
                Frame {
                    pts: frame.pts + jitter,
                    arrival: frame.arrival + jitter,
                }
            })
            .collect();
        let run = run(144, &pictures, MS);
        assert!(run.every_slot_once());
        assert_eq!(run.counts.pushed, pictures.len() as u64);
        assert_eq!((run.counts.repeated, run.counts.dropped), (0, 0));
    }

    #[test]
    fn a_slightly_slower_source_repeats_once_per_beat() {
        // 59.94 into 60 for 60 s: one repeat each time it falls a whole slot behind (16.7 s).
        let run = run(60, &frames(60_000, 1001, 60.0, 4 * MS, MS, 300_000, (0, 0)), MS);
        assert!(run.every_slot_once());
        assert_eq!(run.counts.dropped, 0);
        assert!((3..=4).contains(&run.counts.repeated), "{:?}", run.counts);
        assert!(run.max_error() < period(60) * 0.7);
    }

    #[test]
    fn a_slightly_faster_source_drops_once_per_beat() {
        // 60.06 into 60 for 60 s.
        let run = run(60, &frames(60_060, 1000, 60.0, 4 * MS, MS, 300_000, (0, 0)), MS);
        assert!(run.every_slot_once());
        assert_eq!(run.counts.repeated, 0);
        assert!((3..=4).contains(&run.counts.dropped), "{:?}", run.counts);
        assert!(run.max_error() < period(60) * 0.7);
    }

    #[test]
    fn a_device_with_arrival_jitter_keeps_every_frame() {
        // A capture card stamped on arrival: ±2 ms around its 60 Hz, sitting on a window's edge
        // at first. The windows centre on it: no repeat, no drop after the first second.
        let mut random = Random(5);
        let pictures: Vec<Frame> = (0..600u64)
            .map(|index| {
                let pts = index * S / 60 + S / 120 + random.below(4 * MS) - 2 * MS + 10 * MS;
                Frame { pts, arrival: pts }
            })
            .collect();
        let run = run(60, &pictures, MS);
        assert!(run.every_slot_once());
        assert!(run.counts.repeated + run.counts.dropped <= 2, "{:?}", run.counts);
    }

    #[test]
    fn a_three_second_gap_is_filled_with_180_repeats() {
        let run = run(60, &frames(60, 1, 6.0, MS, MS, 0, (S, 4 * S)), 0);
        assert!(run.every_slot_once());
        assert_eq!(run.counts.repeated, 180);
        assert_eq!(run.counts.dropped, 0);
        assert_eq!(run.slots.len(), 360);
    }

    #[test]
    fn a_frame_late_for_its_repeated_slot_goes_in_the_next() {
        let mut pacer = Pacer::new(100, Duration::ZERO);
        // The first frame at 1 ms: slot 0, windows centred on it.
        assert_eq!(pacer.frame(MS, 2 * MS), (vec![(0, Pick::Current)], Fate::Sent));
        // Slot 1's deadline (window end 16 ms, + 1 ms delay + 1 ms margin): a repeat.
        assert_eq!(pacer.tick(17 * MS), vec![]);
        assert_eq!(pacer.tick(18 * MS), vec![(1, Pick::Last)]);
        // Slot 1's frame comes late: held for slot 2.
        assert_eq!(pacer.frame(11 * MS, 19 * MS), (vec![], Fate::Held));
        // A newer late frame replaces it.
        assert_eq!(pacer.frame(12 * MS, 20 * MS), (vec![], Fate::Held));
        // Slot 2's deadline: the held frame.
        assert_eq!(pacer.tick(40 * MS), vec![(2, Pick::Held)]);
        // Slot 3's own frame, and one more in the same window: dropped.
        assert_eq!(pacer.frame(31 * MS, 32 * MS), (vec![(3, Pick::Current)], Fate::Sent));
        assert_eq!(pacer.frame(33 * MS, 34 * MS), (vec![], Fate::Dropped));
        // Slot 5's frame: slot 4 gets the last frame first.
        assert_eq!(
            pacer.frame(51 * MS, 52 * MS),
            (vec![(4, Pick::Last), (5, Pick::Current)], Fate::Sent)
        );
        assert_eq!(
            pacer.counts(),
            Counts {
                pushed: 4,
                repeated: 2,
                dropped: 2
            }
        );
    }

    #[test]
    fn a_held_frame_gives_way_to_the_next_slots_own() {
        let mut pacer = Pacer::new(100, Duration::ZERO);
        pacer.frame(MS, 2 * MS);
        assert_eq!(pacer.tick(18 * MS), vec![(1, Pick::Last)]);
        assert_eq!(pacer.frame(11 * MS, 19 * MS), (vec![], Fate::Held));
        // Slot 2's own frame comes before its deadline: it wins.
        assert_eq!(pacer.frame(21 * MS, 22 * MS), (vec![(2, Pick::Current)], Fate::Sent));
        assert_eq!(pacer.counts().dropped, 1);
    }

    #[test]
    fn the_first_frame_fills_the_slots_from_zero() {
        let mut pacer = Pacer::new(60, Duration::ZERO);
        // The ezcap's first frame on Linux: 70 ms after the recording's zero, nearest to slot 4.
        let (sends, fate) = pacer.frame(70 * MS, 80 * MS);
        assert_eq!(fate, Fate::Sent);
        assert_eq!(
            sends.iter().map(|&(slot, _)| slot).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4]
        );
        assert!(sends.iter().all(|&(_, pick)| pick == Pick::Current));
        assert_eq!(
            pacer.counts(),
            Counts {
                pushed: 1,
                repeated: 4,
                dropped: 0
            }
        );
    }

    #[test]
    fn nothing_is_repeated_before_the_first_frame() {
        let mut pacer = Pacer::new(60, Duration::ZERO);
        assert_eq!(pacer.next_deadline(), None);
        assert_eq!(pacer.tick(10 * S), vec![]);
    }

    /// 2 s at 60 fps, 1 ms from capture to the feeder, with a stall from 1 s on that lets go
    /// `late` ns after the capture of its first frame: what was held back comes then, in order.
    fn stalled(late: u64) -> Vec<Frame> {
        let mut frames = frames(60, 1, 2.0, 0, MS, 0, (0, 0));
        for frame in frames.iter_mut().filter(|frame| frame.pts >= S) {
            frame.arrival = frame.arrival.max(S + late);
        }
        frames
    }

    #[test]
    fn a_file_keeps_a_frame_90_ms_late() {
        let frames = stalled(90 * MS);
        let file = run_with(FILE_TOLERANCE, 60, &frames, 0);
        assert!(file.every_slot_once());
        assert_eq!(
            (file.counts.pushed, file.counts.repeated, file.counts.dropped),
            (120, 0, 0)
        );
        assert!(file.max_error() < 1.0);
        // The live does not wait for them.
        assert!(run(60, &frames, 0).counts.repeated > 0);
    }

    #[test]
    fn a_file_repeats_once_for_a_frame_150_ms_late() {
        let mut pacer = Pacer::new(20, FILE_TOLERANCE);
        assert_eq!(pacer.frame(0, MS), (vec![(0, Pick::Current)], Fate::Sent));
        // Slot 1 (50 ms): window end 75 ms, + 1 ms delay + 1 ms margin + 100 ms.
        assert_eq!(pacer.next_deadline(), Some(177 * MS));
        assert_eq!(pacer.tick(177 * MS - 1), vec![]);
        assert_eq!(pacer.tick(177 * MS), vec![(1, Pick::Last)]);
        // Its frame, 150 ms late, goes in the next slot, as in a live.
        assert_eq!(pacer.tick(200 * MS), vec![]);
        assert_eq!(pacer.frame(50 * MS, 200 * MS), (vec![], Fate::Held));
        assert_eq!(pacer.counts().repeated, 1);
    }

    #[test]
    fn a_file_sends_a_frame_on_time_at_once() {
        // Each frame is sent by its own arrival: the timer has nothing to do before the next.
        let mut pacer = Pacer::new(60, FILE_TOLERANCE);
        for (index, frame) in frames(60, 1, 2.0, 0, MS, 0, (0, 0)).into_iter().enumerate() {
            assert_eq!(pacer.tick(frame.arrival), vec![]);
            let (sends, fate) = pacer.frame(frame.pts, frame.arrival);
            assert_eq!((sends, fate), (vec![(index as u64, Pick::Current)], Fate::Sent));
        }
    }

    #[test]
    fn only_a_files_deadlines_wait_longer() {
        let mut live = Pacer::new(100, Duration::ZERO);
        let mut file = Pacer::new(100, FILE_TOLERANCE);
        for pacer in [&mut live, &mut file] {
            pacer.frame(MS, 3 * MS);
        }
        // Slot 1's window ends at 16 ms, + 2 ms delay + 1 ms margin.
        assert_eq!(live.next_deadline(), Some(19 * MS));
        assert_eq!(file.next_deadline(), Some(119 * MS));
    }

    /// A file at 100 fps with frames 0 to 9 on time (each 1 ms after its capture), stopped at
    /// 125 ms: slots 10, 11 and 12 are still empty.
    fn stopped_file() -> Pacer {
        let mut pacer = Pacer::new(100, FILE_TOLERANCE);
        for index in 0..10 {
            pacer.frame(index * 10 * MS, index * 10 * MS + MS);
        }
        assert!(!pacer.ended(125 * MS));
        pacer.stop(125 * MS);
        assert!(!pacer.ended(125 * MS));
        pacer
    }

    #[test]
    fn stop_waits_for_the_frames_on_their_way() {
        let mut pacer = stopped_file();
        for slot in 10..13 {
            let now = 200 * MS + slot;
            assert!(!pacer.ended(now));
            assert_eq!(
                pacer.frame(slot * 10 * MS, now),
                (vec![(slot, Pick::Current)], Fate::Sent)
            );
        }
        // The next one was captured after Stop: nothing before it is left.
        assert!(!pacer.ended(201 * MS));
        assert_eq!(pacer.frame(130 * MS, 201 * MS), (vec![], Fate::Dropped));
        assert!(pacer.ended(201 * MS));
        assert_eq!(pacer.finish(), vec![]);
        let counts = pacer.counts();
        assert_eq!((counts.pushed, counts.repeated, counts.dropped), (13, 0, 0));
    }

    #[test]
    fn stop_fills_the_slots_of_frames_that_never_come() {
        let mut pacer = stopped_file();
        for slot in [10, 11] {
            // Its window's end (5 ms past it), + 1 ms delay + 1 ms margin + 100 ms.
            let deadline = (slot * 10 + 107) * MS;
            assert_eq!(pacer.next_deadline(), Some(deadline));
            assert_eq!(pacer.tick(deadline), vec![(slot, Pick::Last)]);
        }
        // 100 ms after Stop, before slot 12's own deadline.
        assert_eq!(pacer.next_deadline(), Some(225 * MS));
        assert!(!pacer.ended(225 * MS - 1));
        assert!(pacer.ended(225 * MS));
        assert_eq!(pacer.finish(), vec![(12, Pick::Last)]);
    }

    #[test]
    fn stop_ends_at_once_with_nothing_on_its_way() {
        // The slot of Stop's own moment was sent.
        let mut pacer = Pacer::new(100, FILE_TOLERANCE);
        pacer.frame(0, MS);
        pacer.stop(3 * MS);
        assert!(pacer.ended(3 * MS));
        assert_eq!(pacer.finish(), vec![]);
        // A live never waits.
        let mut live = Pacer::new(100, Duration::ZERO);
        live.frame(0, MS);
        live.stop(15 * MS);
        assert!(live.ended(15 * MS));
        // Without any frame, the wait still ends.
        let mut empty = Pacer::new(100, FILE_TOLERANCE);
        empty.stop(15 * MS);
        assert!(!empty.ended(114 * MS));
        assert!(empty.ended(115 * MS));
        assert_eq!(empty.finish(), vec![]);
    }

    #[test]
    fn a_late_first_frame_is_no_sign_of_a_slow_encoder() {
        if gst::init().is_err() {
            return;
        }
        let source = gst_app::AppSrc::builder()
            .format(gst::Format::Time)
            .caps(&gst::Caps::new_empty_simple("application/x-test"))
            .build();
        source.set_property("max-bytes", 0u64);
        source.set_property("max-time", 230 * MS);
        capture::set_option(&source, "leaky-type", "downstream");
        // 2 ms for each frame.
        let slow = gst::ElementFactory::make("identity")
            .property("sleep-time", 2_000u32)
            .build()
            .unwrap();
        let sink = gst::ElementFactory::make("fakesink").build().unwrap();
        let pipeline = gst::Pipeline::new();
        let chain = [source.upcast_ref::<gst::Element>(), &slow, &sink];
        pipeline.add_many(chain).unwrap();
        gst::Element::link_many(chain).unwrap();
        pipeline.set_state(gst::State::Playing).unwrap();
        let queue = Queue::new(source);
        let start = Instant::now();
        let time = Time::Simulated { delay: Duration::ZERO };
        let feeder = Feeder::new(queue.clone(), 100, Duration::ZERO, start, time);
        let push = |ms| feeder.push(gst::Buffer::with_size(4).unwrap(), start + Duration::from_millis(ms));
        // The count once no frame is on its way out, where it is neither waiting nor out: a lost one stays lost.
        let settled = || {
            let since = Instant::now();
            loop {
                let frames = queue.frames();
                if frames.lost == 0 || since.elapsed() > Duration::from_secs(2) {
                    return frames;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        // 80 slots before its own, and room for 23.
        push(800);
        assert_eq!(settled(), Frames { pushed: 81, lost: 0 });
        let waited = Instant::now();
        while queue.waiting() > 0 && waited.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        for ms in (810..900).step_by(10) {
            push(ms);
        }
        assert_eq!(settled(), Frames { pushed: 90, lost: 0 });
        assert!(queue.left.load(Ordering::SeqCst) < 60, "some of the first were dropped");
        // Past the first frame, a dropped one is a lost one.
        for ms in (900..2_000).step_by(10) {
            push(ms);
        }
        assert!(queue.frames().lost > 40, "{:?}", queue.frames());
        pipeline.set_state(gst::State::Null).unwrap();
    }

    #[test]
    fn slot_times_are_exact() {
        let pacer = Pacer::new(144, Duration::ZERO);
        assert_eq!(pacer.time_of(144), S);
        assert_eq!(pacer.time_of(1440), 10 * S);
        assert_eq!((0..144).map(|slot| pacer.duration_of(slot)).sum::<u64>(), S);
    }

    #[test]
    fn a_simulated_feeder_repeats_a_gap_whenever_it_is_pushed() {
        if gst::init().is_err() {
            return;
        }
        let source = gst_app::AppSrc::builder().format(gst::Format::Time).build();
        // Pushed long after its captures, all at once: only the captures count.
        let start = Instant::now();
        let time = Time::Simulated {
            delay: Duration::from_millis(5),
        };
        let feeder = Feeder::new(Queue::new(source), 100, Duration::ZERO, start, time);
        let push = |ms| feeder.push(gst::Buffer::with_size(4).unwrap(), start + Duration::from_millis(ms));
        for ms in (0..100).chain(150..200).step_by(10) {
            push(ms);
        }
        let counts = feeder.counts();
        assert_eq!((counts.pushed, counts.repeated, counts.dropped), (15, 5, 0));
    }

    /// A feeder at 100 fps with `tolerance`, stopped after one frame at zero and then given the
    /// frames of `late` (ms after zero): the pts it sent until the end of stream, and its counts.
    fn stopped_feeder(tolerance: Duration, late: impl Fn(&Feeder, Instant)) -> (Vec<u64>, Counts) {
        let source = gst_app::AppSrc::builder()
            .format(gst::Format::Time)
            .caps(&gst::Caps::new_empty_simple("application/x-test"))
            .build();
        let sink = gst_app::AppSink::builder().sync(false).build();
        let pipeline = gst::Pipeline::new();
        pipeline
            .add_many([source.upcast_ref::<gst::Element>(), sink.upcast_ref()])
            .unwrap();
        source.link(&sink).unwrap();
        pipeline.set_state(gst::State::Playing).unwrap();
        // 55 ms of recording: slots 0 to 5 are due.
        let start = Instant::now() - Duration::from_millis(55);
        let feeder = Feeder::new(Queue::new(source), 100, tolerance, start, Time::Real);
        feeder.push(gst::Buffer::with_size(4).unwrap(), start);
        feeder.stop();
        late(&feeder, start);
        let mut pts = Vec::new();
        while let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_seconds(20)) {
            pts.push(sample.buffer().and_then(|b| b.pts()).unwrap().nseconds());
        }
        assert!(sink.is_eos(), "no end of stream");
        let counts = feeder.counts();
        drop(feeder);
        pipeline.set_state(gst::State::Null).unwrap();
        (pts, counts)
    }

    #[test]
    fn a_stopped_feeder_sends_the_late_frames_then_ends_the_stream() {
        if gst::init().is_err() {
            return;
        }
        // A tolerance no slow machine reaches: only the frame captured after Stop ends the wait.
        let (pts, counts) = stopped_feeder(Duration::from_secs(60), |feeder, start| {
            for ms in [10, 20, 30, 40, 50] {
                feeder.push(gst::Buffer::with_size(4).unwrap(), start + Duration::from_millis(ms));
            }
            feeder.push(gst::Buffer::with_size(4).unwrap(), Instant::now());
        });
        assert_eq!(pts[..6], [0, 10 * MS, 20 * MS, 30 * MS, 40 * MS, 50 * MS]);
        assert_eq!((counts.pushed, counts.dropped), (6, 0));
        assert_eq!(pts.len() as u64, counts.pushed + counts.repeated);
    }

    #[test]
    fn a_stopped_feeder_ends_the_stream_when_no_frame_comes() {
        if gst::init().is_err() {
            return;
        }
        let (pts, counts) = stopped_feeder(FILE_TOLERANCE, |_, _| {});
        assert!(pts.len() >= 6, "{pts:?}");
        assert!(pts.windows(2).all(|pair| pair[1] - pair[0] == 10 * MS));
        assert_eq!((counts.pushed, counts.repeated), (1, pts.len() as u64 - 1));
    }

    #[test]
    fn the_feeder_pushes_and_repeats_into_an_appsrc() {
        if gst::init().is_err() {
            return;
        }
        let source = gst_app::AppSrc::builder()
            .format(gst::Format::Time)
            .caps(&gst::Caps::new_empty_simple("application/x-test"))
            .build();
        let sink = gst_app::AppSink::builder().sync(false).build();
        let pipeline = gst::Pipeline::new();
        pipeline
            .add_many([source.upcast_ref::<gst::Element>(), sink.upcast_ref()])
            .unwrap();
        source.link(&sink).unwrap();
        pipeline.set_state(gst::State::Playing).unwrap();

        let start = Instant::now();
        let feeder = Feeder::new(Queue::new(source), 100, Duration::ZERO, start, Time::Real);
        // Captured 30 ms after zero: it fills the three slots before its own.
        feeder.push(gst::Buffer::with_size(4).unwrap(), start + Duration::from_millis(30));
        // Wait for the repeats rather than a fixed time: under the whole workspace's tests the
        // feeder's thread can go 100 ms without the CPU.
        let waited = Instant::now();
        while feeder.counts().repeated < 8 && waited.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let counts = feeder.counts();
        drop(feeder);
        let mut pts = Vec::new();
        while let Some(sample) = sink.try_pull_sample(gst::ClockTime::from_mseconds(50)) {
            pts.push(sample.buffer().and_then(|b| b.pts()).map(gst::ClockTime::nseconds));
        }
        pipeline.set_state(gst::State::Null).unwrap();
        assert_eq!(counts.pushed, 1);
        assert!(counts.repeated >= 8, "{counts:?}");
        assert_eq!(pts.len() as u64, 1 + counts.repeated);
        let pts: Vec<u64> = pts.into_iter().map(Option::unwrap).collect();
        assert_eq!(pts[0], 0);
        assert!(pts.windows(2).all(|pair| pair[1] - pair[0] == 10_000_000));
    }
}
