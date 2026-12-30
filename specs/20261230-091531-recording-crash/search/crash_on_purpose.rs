//! Only for the temporary repository: what the record of a crash is proven with (tasks T002 to T004).
//! Each test runs only when named, so that a run of the whole workspace is not changed by them.

use std::sync::mpsc;
use std::time::Duration;

use gst::prelude::*;

/// Runs a pipeline with the encoder the recording's tests use; `at_frame` runs in its streaming thread.
fn with_a_running_pipeline(at_frame: impl Fn(u32) + Send + Sync + 'static) {
    gst::init().unwrap();
    let pipeline = gst::parse::launch(
        "videotestsrc num-buffers=60 ! video/x-raw,width=640,height=360,framerate=30/1 ! x264enc name=encoder ! fakesink",
    )
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let (sender, done) = mpsc::channel();
    let frames = std::sync::atomic::AtomicU32::new(0);
    let pad = pipeline.by_name("encoder").unwrap().static_pad("sink").unwrap();
    pad.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
        let frame = frames.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        at_frame(frame);
        if frame == 60 {
            let _ = sender.send(());
        }
        gst::PadProbeReturn::Ok
    });
    pipeline.set_state(gst::State::Playing).unwrap();
    let ended = done.recv_timeout(Duration::from_secs(30));
    pipeline.set_state(gst::State::Null).unwrap();
    ended.expect("the pipeline ran to its last frame");
}

#[inline(never)]
fn write_to_an_invalid_address(address: usize) {
    // SAFETY: none. The access violation is the purpose.
    unsafe { std::ptr::with_exposed_provenance_mut::<u32>(address).write_volatile(7) }
}

#[test]
#[ignore = "crashes the process on purpose"]
fn crash_on_purpose() {
    with_a_running_pipeline(|frame| {
        if frame == 30 {
            write_to_an_invalid_address(8);
        }
    });
}

#[test]
#[ignore = "aborts the process on purpose"]
fn abort_on_purpose() {
    with_a_running_pipeline(|frame| {
        if frame == 30 {
            std::process::abort();
        }
    });
}

#[test]
#[ignore = "fails on purpose"]
fn fail_on_purpose() {
    with_a_running_pipeline(|_| {});
    panic!("a check that did not hold");
}

#[test]
#[ignore = "only beside the two above"]
fn pass_on_purpose() {
    with_a_running_pipeline(|_| {});
}
