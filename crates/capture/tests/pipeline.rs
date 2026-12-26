//! The session's pipeline with `videotestsrc` (no device needed): NV12 frames reach `on_frame`
//! with their planes and times, and events arrive in order. Skipped with a message when
//! GStreamer cannot start.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use capturax_capture::{DeviceError, Frame, PixelFormat, Range, RangeChoice, Session, SessionEvent};

/// What the callbacks saw, in order.
enum Seen {
    Event(SessionEvent),
    Frame(Frame),
}

fn gstreamer_available() -> bool {
    if let Err(err) = gst::init() {
        eprintln!("skipped: GStreamer cannot start ({err})");
        return false;
    }
    if gst::ElementFactory::find("videotestsrc").is_none() {
        eprintln!("skipped: videotestsrc is missing");
        return false;
    }
    true
}

fn test_video(session: u64) -> (Session, mpsc::Receiver<Seen>) {
    let (tx, rx) = mpsc::channel();
    let frames = tx.clone();
    let frames = std::sync::Mutex::new(frames);
    let events = std::sync::Mutex::new(tx);
    let session = Session::test_video(
        640,
        360,
        30,
        session,
        move |frame| {
            let _ = frames.lock().unwrap().send(Seen::Frame(frame));
        },
        move |event| {
            let _ = events.lock().unwrap().send(Seen::Event(event));
        },
    );
    (session, rx)
}

#[test]
fn nv12_frames_and_events_in_order() {
    if !gstreamer_available() {
        return;
    }
    let (session, rx) = test_video(7);
    let mut order = Vec::new();
    let mut frames = 0;
    while frames < 5 {
        match rx.recv_timeout(Duration::from_secs(10)).expect("the test video plays") {
            Seen::Event(event) => order.push(event),
            Seen::Frame(frame) => {
                assert_eq!(frame.format, PixelFormat::Nv12);
                assert_eq!((frame.width, frame.height), (640, 360));
                assert_eq!(frame.session, 7);
                let planes = frame.planes();
                assert_eq!(planes.len(), 2);
                assert_eq!(planes[0].bytes.len(), 640 * 360);
                assert_eq!(planes[0].stride, 640);
                assert_eq!(planes[1].bytes.len(), 640 * 180);
                assert!(frame.captured <= frame.ready, "captured before ready");
                frames += 1;
            }
        }
    }
    assert!(
        matches!(
            order.as_slice(),
            [
                SessionEvent::Playing {
                    format: PixelFormat::Nv12,
                    ..
                },
                SessionEvent::Range(_),
                SessionEvent::FirstFrame
            ]
        ),
        "events: {order:?}"
    );
    session.close();
    session.close();
}

#[test]
fn set_range_applies_to_the_next_frames_without_a_restart() {
    if !gstreamer_available() {
        return;
    }
    let (session, rx) = test_video(3);
    let next_frame = || loop {
        match rx.recv_timeout(Duration::from_secs(10)).expect("the test video plays") {
            Seen::Frame(frame) => return frame,
            Seen::Event(_) => {}
        }
    };
    // The test video declares no range: Auto uses Limited (the ball's black is not below 16).
    assert_eq!(next_frame().range, Range::Limited);
    session.set_range(RangeChoice::Full);
    // A frame already copied may still carry the old range; the ones after carry the new one.
    let mut events = Vec::new();
    let mut full = false;
    for _ in 0..5 {
        let frame = loop {
            match rx.recv_timeout(Duration::from_secs(10)).expect("the test video plays") {
                Seen::Frame(frame) => break frame,
                Seen::Event(event) => events.push(event),
            }
        };
        full = frame.range == Range::Full;
    }
    assert!(full, "frames after set_range(Full) are Full");
    assert!(events.contains(&SessionEvent::Range(Range::Full)), "events: {events:?}");
    assert!(
        !events.iter().any(|e| matches!(e, SessionEvent::Playing { .. })),
        "no restart: {events:?}"
    );
    session.close();
}

/// The test video at 30 fps counting the preview's frames, events ignored.
fn counted_video(session: u64) -> (Session, Arc<AtomicU64>) {
    let frames = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&frames);
    let session = Session::test_video(
        640,
        360,
        30,
        session,
        move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        },
        |_| {},
    );
    (session, frames)
}

/// Waits until the counter passes `at_least`, at most 10 s.
fn wait_for(counter: &AtomicU64, at_least: u64) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while counter.load(Ordering::SeqCst) < at_least {
        assert!(
            Instant::now() < deadline,
            "only {} frames",
            counter.load(Ordering::SeqCst)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Preview frames over `span`.
fn preview_frames_over(frames: &AtomicU64, span: Duration) -> u64 {
    let before = frames.load(Ordering::SeqCst);
    std::thread::sleep(span);
    frames.load(Ordering::SeqCst) - before
}

#[test]
fn a_tap_receives_the_buffers_with_their_capture_time() {
    if !gstreamer_available() {
        return;
    }
    // Asked for before the pipeline exists (it is built on a worker) and while it plays.
    let (session, frames) = counted_video(11);
    let (tx, early) = mpsc::channel();
    let tx = Mutex::new(tx);
    let first = session.tap(2, move |buffer, captured| {
        let _ = tx.lock().unwrap().send((buffer.size(), captured, Instant::now()));
    });
    wait_for(&frames, 3);
    let (tx, late) = mpsc::channel();
    let tx = Mutex::new(tx);
    let second = session.tap(2, move |buffer, captured| {
        let _ = tx.lock().unwrap().send((buffer.size(), captured, Instant::now()));
    });
    for taps in [&early, &late] {
        for _ in 0..5 {
            let (size, captured, received) = taps
                .recv_timeout(Duration::from_secs(10))
                .expect("the tap gets buffers");
            assert_eq!(size, 640 * 360 * 3 / 2, "an NV12 frame");
            assert!(captured <= received, "captured before received");
            assert!(
                received - captured < Duration::from_secs(1),
                "captured {:?} ago",
                received - captured
            );
        }
    }
    assert_eq!(first.dropped(), 0);
    drop(second);
    drop(first);
    session.close();
}

#[test]
fn removing_a_tap_while_playing_keeps_the_preview_flowing() {
    if !gstreamer_available() {
        return;
    }
    let (session, frames) = counted_video(12);
    wait_for(&frames, 3);
    let taps = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&taps);
    let tap = session.tap(2, move |_, _| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    wait_for(&taps, 5);
    drop(tap);
    let after_drop = taps.load(Ordering::SeqCst);
    let flowing = preview_frames_over(&frames, Duration::from_millis(1000));
    assert!(flowing >= 20, "{flowing} preview frames in 1 s after the tap left");
    assert_eq!(taps.load(Ordering::SeqCst), after_drop, "no buffer after the tap left");
    // A new tap on the same tee works.
    let again = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&again);
    let _tap = session.tap(2, move |_, _| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    wait_for(&again, 3);
    session.close();
}

#[test]
fn a_blocked_tap_does_not_slow_the_preview() {
    if !gstreamer_available() {
        return;
    }
    let (session, frames) = counted_video(13);
    wait_for(&frames, 3);
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let entered = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&entered);
    let tap = session.tap(2, move |_, _| {
        counter.fetch_add(1, Ordering::SeqCst);
        // Blocks until `release` is dropped.
        let _ = gate.lock().unwrap().recv();
    });
    wait_for(&entered, 1);
    let started = frames.load(Ordering::SeqCst);
    let flowing = preview_frames_over(&frames, Duration::from_millis(1000));
    assert!(flowing >= 20, "{flowing} preview frames in 1 s with the tap blocked");
    // Every frame after the queue filled was dropped and counted (2 queued, 1 in the callback).
    let pushed = frames.load(Ordering::SeqCst) - started;
    let dropped = tap.dropped();
    assert!(
        dropped + 4 >= pushed && dropped <= pushed + 4,
        "dropped {dropped} of about {pushed}"
    );
    drop(release);
    drop(tap);
    session.close();
}

#[test]
fn not_presenting_stops_the_frames_but_not_the_taps() {
    if !gstreamer_available() {
        return;
    }
    let (session, frames) = counted_video(14);
    wait_for(&frames, 3);
    let taps = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&taps);
    let _tap = session.tap(2, move |_, _| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    session.set_presenting(false);
    // A frame already being copied may still arrive.
    std::thread::sleep(Duration::from_millis(100));
    let tapped = taps.load(Ordering::SeqCst);
    assert_eq!(
        preview_frames_over(&frames, Duration::from_millis(500)),
        0,
        "no frame while not presenting"
    );
    assert!(taps.load(Ordering::SeqCst) >= tapped + 10, "the tap keeps flowing");
    session.set_presenting(true);
    let flowing = preview_frames_over(&frames, Duration::from_millis(500));
    assert!(flowing >= 10, "{flowing} frames after presenting again");
    session.close();
}

#[test]
fn no_frame_within_five_seconds_is_no_signal() {
    if !gstreamer_available() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let started = std::time::Instant::now();
    let session = Session::test_without_frames(3, move |event| {
        let _ = tx.lock().unwrap().send(event);
    });
    let failure = loop {
        match rx.recv_timeout(Duration::from_secs(10)).expect("an error within 10 s") {
            SessionEvent::Error(failure) => break failure,
            SessionEvent::FirstFrame => panic!("num-buffers=0 gave a frame"),
            _ => {}
        }
    };
    let waited = started.elapsed();
    assert_eq!((failure.error, failure.played), (DeviceError::NoSignal, false));
    assert!(waited >= Duration::from_secs(5), "after {waited:?}");
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "one error only");
    session.close();
}

#[test]
fn frames_that_stop_are_no_signal_after_three_seconds() {
    if !gstreamer_available() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let session = Session::test_that_stops(15, 4, move |event| {
        let _ = tx.lock().unwrap().send((Instant::now(), event));
    });
    let mut first = None;
    let (at, failure) = loop {
        match rx.recv_timeout(Duration::from_secs(10)).expect("an error within 10 s") {
            (at, SessionEvent::FirstFrame) => first = Some(at),
            (at, SessionEvent::Error(failure)) => break (at, failure),
            _ => {}
        }
    };
    let first = first.expect("frames before the stall");
    assert_eq!((failure.error, failure.played), (DeviceError::NoSignal, true));
    // 15 frames at 30 fps end about 0.5 s after the first; the stall is 3 s later.
    let waited = at - first;
    assert!(waited >= Duration::from_secs(3), "after {waited:?}");
    assert!(waited < Duration::from_secs(5), "after {waited:?}");
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "one error only");
    session.close();
}
