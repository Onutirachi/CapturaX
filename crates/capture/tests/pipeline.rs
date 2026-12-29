//! The session's pipeline with `videotestsrc` (no device needed): NV12 frames reach `on_frame`
//! with their planes and times, and events arrive in order. Skipped with a message when
//! GStreamer cannot start.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use capturax_capture::mode::Format;
use capturax_capture::{
    ColorChoice, DeviceError, Frame, Matrix, Mode, PixelFormat, Range, RangeChoice, Session, SessionEvent,
    StandardChoice, conversion, still,
};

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
fn a_range_applies_to_the_next_frames_without_a_restart() {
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
    session.set_color(ColorChoice {
        range: RangeChoice::Full,
        ..ColorChoice::default()
    });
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
    assert!(full, "frames after Full are Full");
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

/// Color bars at 75 %, as RGB.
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
const BAR: usize = 160;
const BARS_SIZE: (usize, usize) = (BAR * BARS.len(), 720);

/// `rgb` in `matrix` and `range`, by the standards' own formulas.
fn yuv([r, g, b]: [u8; 3], matrix: Matrix, range: Range) -> [u8; 3] {
    let (kr, kb) = match matrix {
        Matrix::Bt601 => (0.299, 0.114),
        Matrix::Bt709 => (0.2126, 0.0722),
    };
    let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.0);
    let y = kr * r + (1.0 - kr - kb) * g + kb * b;
    let (u, v) = ((b - y) / (2.0 * (1.0 - kb)), (r - y) / (2.0 * (1.0 - kr)));
    let (floor, luma, chroma) = match range {
        Range::Full => (0.0, 255.0, 255.0),
        Range::Limited => (16.0, 219.0, 224.0),
    };
    [floor + luma * y, 128.0 + chroma * u, 128.0 + chroma * v].map(|v| v.round().clamp(0.0, 255.0) as u8)
}

/// One frame of the bars: a card's NV12, painted in `matrix` and `range`.
fn nv12_bars(matrix: Matrix, range: Range) -> Vec<u8> {
    let (width, height) = BARS_SIZE;
    let bars = BARS.map(|bar| yuv(bar, matrix, range));
    let luma: Vec<u8> = (0..width).map(|x| bars[x / BAR][0]).collect();
    let chroma: Vec<u8> = (0..width).map(|x| bars[x / BAR][1 + x % 2]).collect();
    let mut picture = luma.repeat(height);
    picture.extend(chroma.repeat(height / 2));
    picture
}

/// A card that sends `picture` in `format` at 30 fps and declares `declared`.
fn card(
    format: Format,
    picture: Vec<u8>,
    declared: Option<&str>,
    color: ColorChoice,
) -> (Session, mpsc::Receiver<Seen>) {
    let picture = gst::Buffer::from_slice(picture);
    card_sending(format, declared, color, move |source| {
        let _ = source.push_buffer(picture.copy());
    })
}

/// [`card`], with `send` called for each frame.
fn card_sending(
    format: Format,
    declared: Option<&str>,
    color: ColorChoice,
    send: impl Fn(&gst_app::AppSrc) + Send + Sync + 'static,
) -> (Session, mpsc::Receiver<Seen>) {
    let mode = Mode {
        width: BARS_SIZE.0 as u32,
        height: BARS_SIZE.1 as u32,
        fps: (30, 1),
        format,
        manual_only: false,
    };
    let mut caps = mode.caps();
    if let Some(declared) = declared {
        caps.make_mut().set("colorimetry", declared);
    }
    let source = gst_app::AppSrc::builder()
        .caps(&caps)
        .is_live(true)
        .do_timestamp(true)
        .format(gst::Format::Time)
        .callbacks(
            gst_app::AppSrcCallbacks::builder()
                .need_data(move |source, _| {
                    std::thread::sleep(Duration::from_millis(33));
                    send(source);
                })
                .build(),
        )
        .build();
    let (tx, rx) = mpsc::channel();
    let (frames, events) = (Mutex::new(tx.clone()), Mutex::new(tx));
    let session = Session::open_element(
        source.into(),
        &mode,
        color,
        1,
        move |frame| {
            let _ = frames.lock().unwrap().send(Seen::Frame(frame));
        },
        move |event| {
            let _ = events.lock().unwrap().send(Seen::Event(event));
        },
    );
    (session, rx)
}

/// The next frame `wanted` takes, and the events before it.
fn frame_where(rx: &mpsc::Receiver<Seen>, wanted: impl Fn(&Frame) -> bool) -> (Frame, Vec<SessionEvent>) {
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_secs(10)).expect("the card plays") {
            Seen::Frame(frame) if wanted(&frame) => return (frame, events),
            Seen::Frame(_) => {}
            Seen::Event(event) => events.push(event),
        }
    }
    panic!("no such frame; events: {events:?}");
}

/// How far the bars are from their true colors at most, of 255: as the preview's shader draws the
/// frame (its rows on the bar's own values) and in a still of it.
fn off_by(frame: &Frame) -> (f32, u8) {
    let still = still(frame);
    let rows = conversion(frame.matrix, frame.range);
    let planes = frame.planes();
    let (mut preview, mut picture) = (0.0f32, 0u8);
    for (n, bar) in BARS.iter().enumerate() {
        let (x, y) = (n * BAR + BAR / 2, BARS_SIZE.1 / 2);
        let chroma = &planes[1].bytes.as_slice()[y / 2 * planes[1].stride + x..];
        let luma = planes[0].bytes.as_slice()[y * planes[0].stride + x];
        let value = [luma, chroma[0], chroma[1]].map(|v| f32::from(v) / 255.0);
        let pixel = &still.rgb[(y * BARS_SIZE.0 + x) * 3..][..3];
        for ((row, truth), shown) in rows.iter().zip(bar).zip(pixel) {
            let drawn = row[0] * value[0] + row[1] * value[1] + row[2] * value[2] + row[3];
            preview = preview.max((drawn.clamp(0.0, 1.0) * 255.0 - f32::from(*truth)).abs());
            picture = picture.max(shown.abs_diff(*truth));
        }
    }
    (preview, picture)
}

fn right((preview, still): (f32, u8)) -> bool {
    preview <= 3.0 && still <= 3
}

/// Compatibility SC-006, preview and screenshot: a card that declares the wrong standard, or
/// none, shows its true colors with the right one chosen, in both ranges.
#[test]
fn the_right_standard_gives_the_bars_their_true_colors() {
    if !gstreamer_available() {
        return;
    }
    let cases = [
        (Matrix::Bt601, StandardChoice::Bt601, Some("bt709")),
        // Nothing declared at 720p is read as BT.709.
        (Matrix::Bt601, StandardChoice::Bt601, None),
        (Matrix::Bt709, StandardChoice::Bt709, Some("bt601")),
    ];
    for (painted, standard, declared) in cases {
        for (range, choice) in [(Range::Limited, RangeChoice::Limited), (Range::Full, RangeChoice::Full)] {
            let case = format!("{painted:?} {range:?} declared {declared:?}");
            let bars = || nv12_bars(painted, range);
            let color = |standard| ColorChoice {
                range: choice,
                standard,
            };
            // From the first frame on.
            let (session, rx) = card(Format::Nv12, bars(), declared, color(standard));
            let (frame, events) = frame_where(&rx, |_| true);
            assert!(right(off_by(&frame)), "{case}: {:?}", off_by(&frame));
            assert!(
                events.contains(&SessionEvent::Playing {
                    format: PixelFormat::Nv12,
                    matrix: painted
                }),
                "{case}: {events:?}"
            );
            session.close();
            // Auto believes the card; the choice applies while it plays, and so does the way back.
            let (session, rx) = card(Format::Nv12, bars(), declared, color(StandardChoice::Auto));
            let (frame, _) = frame_where(&rx, |_| true);
            let wrong = frame.matrix;
            assert_ne!(wrong, painted, "{case}");
            assert!(!right(off_by(&frame)), "{case}: the matrices look the same");
            for (standard, matrix) in [(standard, painted), (StandardChoice::Auto, wrong)] {
                session.set_color(color(standard));
                let (frame, events) = frame_where(&rx, |frame| frame.matrix == matrix);
                assert_eq!(right(off_by(&frame)), matrix == painted, "{case}: {:?}", off_by(&frame));
                assert_eq!(frame.range, range, "{case}");
                assert_eq!(events, [SessionEvent::Matrix(matrix)], "{case}: no restart");
            }
            session.close();
        }
    }
}

/// A card that sends RGB has no standard: a choice does not touch its colors, which the pipeline
/// itself turned into NV12.
#[test]
fn a_standard_leaves_an_rgb_card_alone() {
    if !gstreamer_available() {
        return;
    }
    let row: Vec<u8> = (0..BARS_SIZE.0)
        .flat_map(|x| {
            let [r, g, b] = BARS[x / BAR];
            [b, g, r]
        })
        .collect();
    let picture = row.repeat(BARS_SIZE.1);
    for standard in [StandardChoice::Auto, StandardChoice::Bt601, StandardChoice::Bt709] {
        let color = ColorChoice {
            standard,
            ..ColorChoice::default()
        };
        let (session, rx) = card(Format::Other("BGR".into()), picture.clone(), None, color);
        let (frame, _) = frame_where(&rx, |_| true);
        assert_eq!(frame.format, PixelFormat::Nv12);
        assert!(right(off_by(&frame)), "{standard:?}: {:?}", off_by(&frame));
        session.close();
    }
}

/// Compatibility FR-014: Auto leaves a wrong declared range only after three samplings in a row,
/// half a second apart, and judges again when the signal changes while it plays.
#[test]
fn auto_changes_the_range_on_repeated_evidence_and_judges_a_new_signal_again() {
    if !gstreamer_available() {
        return;
    }
    let full = gst::Buffer::from_slice(nv12_bars(Matrix::Bt709, Range::Full));
    let limited = gst::Buffer::from_slice(nv12_bars(Matrix::Bt601, Range::Limited));
    let changed = Arc::new(AtomicBool::new(false));
    let change = changed.clone();
    let (session, rx) = card_sending(Format::Nv12, Some("bt709"), ColorChoice::default(), move |source| {
        if !change.load(Ordering::SeqCst) {
            let _ = source.push_buffer(full.copy());
            return;
        }
        let mut caps = source.caps().expect("the card has caps");
        caps.make_mut().set("colorimetry", "bt601");
        source.set_caps(Some(&caps));
        let _ = source.push_buffer(limited.copy());
    });
    let (first, _) = frame_where(&rx, |_| true);
    assert_eq!(first.range, Range::Limited, "the declared range first");
    let (frame, events) = frame_where(&rx, |frame| frame.range == Range::Full);
    assert!(events.contains(&SessionEvent::Range(Range::Full)), "{events:?}");
    let after = frame.ready.duration_since(first.captured);
    assert!(after >= Duration::from_secs(1), "Full after {after:?}");

    changed.store(true, Ordering::SeqCst);
    let (frame, events) = frame_where(&rx, |frame| frame.matrix == Matrix::Bt601);
    assert_eq!(frame.range, Range::Limited, "judged again: {events:?}");
    assert!(events.contains(&SessionEvent::Range(Range::Limited)), "{events:?}");
    session.close();
}
