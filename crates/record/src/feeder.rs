//! The video feeder (research R8): a steady stream into the encoder. Each source frame is pushed
//! in its output slot, the nearest point of the output's grid to its `pts` (so a frame and the
//! next slot's repeat never share a time: direct link research R21), the first one also in every
//! slot before its own, from zero; a frame whose slot already went out takes the next one, at
//! most one after its own, else it is dropped (a source faster than the recording's rate); when the
//! source gives nothing for 1.5 frame intervals, the last frame is pushed again at the
//! recording's rate until frames return.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What the feeder did, for the SC-002 log.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub pushed: u64,
    pub repeated: u64,
    pub dropped: u64,
}

/// The feeder's decisions, without buffers or threads. Times are nanoseconds of the recording's
/// running time (research R2: `captured − recording start`).
#[derive(Debug, Clone)]
pub struct Pacer {
    /// One output frame's length in ns.
    interval: u64,
    /// The output's rate: a slot's time is exact (`slot × 10⁹ / fps`), so whole tenths of a second
    /// fall on slots (the live's 100 ms chunks).
    fps: u64,
    /// The output slot of the last frame sent (pushed or repeated).
    slot: Option<u64>,
    /// When the last frame was sent: a source frame's arrival, or a repeat's time.
    sent_at: u64,
    /// Whether the last frame sent was a repeat.
    repeating: bool,
    counts: Counts,
}

impl Pacer {
    pub fn new(fps: u32) -> Self {
        Self {
            interval: 1_000_000_000 / u64::from(fps.max(1)),
            fps: u64::from(fps.max(1)),
            slot: None,
            sent_at: 0,
            repeating: false,
            counts: Counts::default(),
        }
    }

    /// One output frame's length in ns.
    pub fn interval(&self) -> u64 {
        self.interval
    }

    /// Before the first frame, stamped `pts`: the slots before its own, which it fills too
    /// (counted as repeats), so the video starts at the recording's zero like every track
    /// (research R4: `mp4mux` starts each track at `media_time = 0`). 0 after the first.
    pub fn lead(&mut self, pts: u64) -> u64 {
        if self.slot.is_some() {
            return 0;
        }
        let slots = self.slot_of(pts);
        self.counts.repeated += slots;
        slots
    }

    /// The output slot of a frame stamped `pts`: the nearest point of the output's grid.
    fn slot_of(&self, pts: u64) -> u64 {
        (pts * self.fps + 500_000_000) / 1_000_000_000
    }

    /// The time of output slot `slot`.
    pub fn time_of(&self, slot: u64) -> u64 {
        slot * 1_000_000_000 / self.fps
    }

    /// A source frame stamped `pts` arrived at `now`: the time to push it with, or None to drop
    /// it. Its slot is the nearest point of the output's grid; when a frame or a repeat already
    /// went out there, the next slot, at most one slot after its own (a source at the output's
    /// rate whose frames jitter across a slot's edge, or come a little late after a repeat, loses
    /// none: direct link research R21); else it is dropped (a source faster than the output).
    pub fn frame(&mut self, pts: u64, now: u64) -> Option<u64> {
        let own = self.slot_of(pts);
        let slot = match self.slot {
            Some(last) if own < last => None,
            Some(last) if own == last => Some(own + 1),
            _ => Some(own),
        };
        let Some(slot) = slot else {
            self.counts.dropped += 1;
            return None;
        };
        self.slot = Some(slot);
        self.sent_at = now;
        self.repeating = false;
        self.counts.pushed += 1;
        Some(self.time_of(slot))
    }

    /// The timer at `now`: the `pts` to repeat the last frame with, when the source has been
    /// silent for 1.5 frame intervals (then one interval between repeats).
    pub fn tick(&mut self, now: u64) -> Option<u64> {
        let last = self.slot?;
        let wait = if self.repeating {
            self.interval
        } else {
            self.interval * 3 / 2
        };
        if now < self.sent_at + wait {
            return None;
        }
        let slot = last + 1;
        self.slot = Some(slot);
        // Repeats keep the rate even when the timer runs late.
        self.sent_at = if self.repeating {
            self.sent_at + self.interval
        } else {
            now
        };
        self.repeating = true;
        self.counts.repeated += 1;
        Some(self.time_of(slot))
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }
}

struct State {
    pacer: Pacer,
    last: Option<gst::Buffer>,
    /// Set by [`Feeder::halt`]: nothing more is pushed.
    halted: bool,
}

/// Feeds an `appsrc` from source frames (research R8): pushes or drops each frame through a
/// [`Pacer`] and repeats the last one from a timer thread. Stops when dropped.
pub struct Feeder {
    state: Arc<Mutex<State>>,
    source: gst_app::AppSrc,
    start: Instant,
    stop: Option<mpsc::Sender<()>>,
    timer: Option<JoinHandle<()>>,
}

impl Feeder {
    /// A feeder at `fps` into `source`; `start` is the recording's time zero.
    pub fn new(source: gst_app::AppSrc, fps: u32, start: Instant) -> Feeder {
        let state = Arc::new(Mutex::new(State {
            pacer: Pacer::new(fps),
            last: None,
            halted: false,
        }));
        let (stop, stopped) = mpsc::channel::<()>();
        let timer = {
            let (state, source) = (state.clone(), source.clone());
            let period = Duration::from_nanos(Pacer::new(fps).interval() / 4);
            std::thread::Builder::new()
                .name("record-feeder".into())
                .spawn(move || {
                    while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(period) {
                        let now = elapsed_ns(start, Instant::now());
                        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
                        if state.halted {
                            break;
                        }
                        let Some(pts) = state.pacer.tick(now) else {
                            continue;
                        };
                        let interval = state.pacer.interval();
                        if let Some(last) = state.last.clone() {
                            send(&source, last, pts, interval);
                        }
                    }
                })
                .map_err(|e| log::error!("feeder: no timer thread: {e}"))
                .ok()
        };
        Feeder {
            state,
            source,
            start,
            stop: Some(stop),
            timer,
        }
    }

    /// A source frame captured at `captured`.
    pub fn push(&self, buffer: gst::Buffer, captured: Instant) {
        let now = Instant::now();
        let pts = elapsed_ns(self.start, captured);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.halted {
            return;
        }
        let interval = state.pacer.interval();
        for slot in 0..state.pacer.lead(pts) {
            send(&self.source, buffer.clone(), state.pacer.time_of(slot), interval);
        }
        let Some(out) = state.pacer.frame(pts, elapsed_ns(self.start, now)) else {
            return;
        };
        state.last = Some(buffer.clone());
        // Pushed under the lock so the timer's repeats keep their order.
        send(&self.source, buffer, out, interval);
    }

    /// Stops pushing: frames and repeats after this are ignored (before the end of the stream).
    pub fn halt(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.halted = true;
        state.last = None;
    }

    pub fn counts(&self) -> Counts {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).pacer.counts()
    }
}

impl Drop for Feeder {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(timer) = self.timer.take() {
            let _ = timer.join();
        }
    }
}

fn elapsed_ns(start: Instant, at: Instant) -> u64 {
    at.saturating_duration_since(start).as_nanos() as u64
}

/// Pushes `buffer` stamped `pts` (a shallow copy when it is shared: the memory is not copied).
fn send(source: &gst_app::AppSrc, mut buffer: gst::Buffer, pts: u64, interval: u64) {
    {
        let buffer = buffer.make_mut();
        buffer.set_pts(gst::ClockTime::from_nseconds(pts));
        buffer.set_dts(gst::ClockTime::NONE);
        buffer.set_duration(gst::ClockTime::from_nseconds(interval));
    }
    if let Err(e) = source.push_buffer(buffer) {
        log::debug!("feeder: push refused: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gst::prelude::*;

    const MS: u64 = 1_000_000;

    /// Runs `seconds` of a source at `source_fps` (frames arriving `latency` ns after their
    /// `pts`, none in `gap`) with a 1 ms timer; the pts sent, in order.
    fn run(pacer: &mut Pacer, source_fps: u32, seconds: f64, latency: u64, gap: (u64, u64)) -> Vec<u64> {
        let source_interval = 1_000_000_000 / u64::from(source_fps);
        let end = (seconds * 1e9) as u64;
        let mut sent = Vec::new();
        let mut next_frame = 0u64;
        for now in (0..end).step_by(MS as usize) {
            while next_frame + latency <= now {
                let pts = next_frame;
                next_frame += source_interval;
                if (gap.0..gap.1).contains(&pts) {
                    continue;
                }
                if let Some(out) = pacer.frame(pts, now) {
                    sent.push(out);
                }
            }
            if let Some(pts) = pacer.tick(now) {
                sent.push(pts);
            }
        }
        sent
    }

    fn increasing(sent: &[u64]) -> bool {
        sent.windows(2).all(|pair| pair[0] < pair[1])
    }

    #[test]
    fn sixty_in_sixty_out() {
        let mut pacer = Pacer::new(60);
        let sent = run(&mut pacer, 60, 2.0, 0, (0, 0));
        let counts = pacer.counts();
        assert_eq!((counts.pushed, counts.repeated, counts.dropped), (120, 0, 0));
        assert_eq!(sent.len(), 120);
        assert!(increasing(&sent));
    }

    #[test]
    fn a_late_source_is_not_repeated() {
        // 20 ms from capture to the feeder: more than 1.5 intervals, yet no repeats.
        let mut pacer = Pacer::new(60);
        run(&mut pacer, 60, 2.0, 20 * MS, (0, 0));
        let counts = pacer.counts();
        assert_eq!((counts.repeated, counts.dropped), (0, 0));
    }

    #[test]
    fn one_twenty_in_sixty_out() {
        let mut pacer = Pacer::new(60);
        let sent = run(&mut pacer, 120, 2.0, 0, (0, 0));
        let counts = pacer.counts();
        // Every slot of the two seconds gets one frame, and the last frame takes the slot after
        // them (one slot late at most).
        assert_eq!((counts.pushed, counts.repeated), (121, 0));
        assert_eq!(counts.dropped, 119);
        assert!(increasing(&sent));
    }

    #[test]
    fn a_three_second_gap_is_filled_with_180_repeats() {
        let mut pacer = Pacer::new(60);
        let sent = run(&mut pacer, 60, 6.0, 0, (1_000_000_000, 4_000_000_000));
        let counts = pacer.counts();
        assert_eq!(counts.repeated, 180);
        assert_eq!(counts.dropped, 0);
        // Every slot of the six seconds is filled once: no jump on resume.
        assert_eq!(sent.len(), 360);
        let interval = pacer.interval();
        assert!(sent.windows(2).all(|pair| pair[1] / interval == pair[0] / interval + 1));
    }

    #[test]
    fn a_screen_at_the_outputs_rate_loses_no_picture() {
        // A 144 Hz screen captured as it is composed: its refresh is not exactly the output's
        // rate, so its frames drift across the slots' edges, with a little jitter.
        let mut pacer = Pacer::new(144);
        let period = 1e9 / 143.98;
        let mut seed = 7u64;
        let mut sent = Vec::new();
        for index in 0..1440u64 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let jitter = (seed >> 33) % 600_000;
            let pts = (index as f64 * period) as u64 + 1_000_000 + jitter - 300_000;
            let now = pts + 2 * MS;
            if let Some(tick) = pacer.tick(now) {
                sent.push(tick);
            }
            if let Some(out) = pacer.frame(pts, now) {
                sent.push(out);
            }
        }
        let counts = pacer.counts();
        assert_eq!((counts.pushed, counts.dropped, counts.repeated), (1440, 0, 0));
        assert!(increasing(&sent));
        assert!(sent.iter().all(|&out| out == pacer.time_of(pacer.slot_of(out))));
    }

    #[test]
    fn a_frame_late_after_a_repeat_takes_the_next_slot() {
        let mut pacer = Pacer::new(30);
        let interval = pacer.interval();
        assert_eq!(pacer.frame(0, 0), Some(0));
        assert_eq!(pacer.tick(interval), None);
        // 1.5 intervals of silence: a repeat in the next slot.
        assert_eq!(pacer.tick(interval * 3 / 2), Some(pacer.time_of(1)));
        assert_eq!(pacer.tick(interval * 2), None);
        assert_eq!(pacer.tick(interval * 5 / 2), Some(pacer.time_of(2)));
        // The frame of a slot already repeated goes out in the next one; the next slot's frame
        // follows it, one slot late.
        assert_eq!(
            pacer.frame(2 * interval + 5, interval * 5 / 2 + 5),
            Some(pacer.time_of(3))
        );
        assert_eq!(pacer.frame(3 * interval + 5, interval * 3 + 5), Some(pacer.time_of(4)));
        // A frame older than the last slot is dropped.
        assert_eq!(pacer.frame(3 * interval + 9, interval * 3 + 9), None);
        assert_eq!(pacer.tick(interval * 4), None);
        assert_eq!(
            pacer.counts(),
            Counts {
                pushed: 3,
                repeated: 2,
                dropped: 1
            }
        );
    }

    #[test]
    fn the_first_frame_fills_the_slots_from_zero() {
        let mut pacer = Pacer::new(60);
        let interval = pacer.interval();
        // The ezcap's first frame on Linux: 70 ms after the recording's zero, nearest to slot 4.
        assert_eq!(pacer.lead(70 * MS), 4);
        assert_eq!(pacer.frame(70 * MS, 80 * MS), Some(pacer.time_of(4)));
        assert_eq!(pacer.lead(10 * interval), 0);
        assert_eq!(
            pacer.counts(),
            Counts {
                pushed: 1,
                repeated: 4,
                dropped: 0
            }
        );
        // A first frame in slot 0 has nothing before it.
        assert_eq!(Pacer::new(60).lead(interval / 2 - 1), 0);
    }

    #[test]
    fn nothing_is_repeated_before_the_first_frame() {
        let mut pacer = Pacer::new(60);
        assert_eq!(pacer.tick(10_000_000_000), None);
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
        let feeder = Feeder::new(source, 100, start);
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
