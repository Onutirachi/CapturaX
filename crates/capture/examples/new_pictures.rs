//! New pictures a second in a video file (spec 20261210-141616-direct-link FR-043): a recording,
//! or a headless viewer's `live.mp4`, of testufo.com on a 144 Hz screen.
//!
//! ```sh
//! cargo run -p capturax-capture --example new_pictures -- <file> [skip seconds]
//! ```
//!
//! Decodes the file into 320 × 180 gray pictures and counts those that differ from the one
//! before (some pixel by more than 12 levels, so a repeated picture's coding noise is not one):
//! with the UFOs moving, every picture the capture took is new. Prints the frames and the new
//! pictures a second, after skipping the first seconds (the start).

use gst::prelude::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = std::path::absolute(args.first().expect("a file")).unwrap();
    let skip: f64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(2.0);
    gst::init().unwrap();
    let uri = gst::glib::filename_to_uri(&path, None).unwrap();
    let pipeline = gst::parse::launch(&format!(
        "uridecodebin uri=\"{uri}\" ! videoconvert ! videoscale ! video/x-raw,format=GRAY8,width=320,height=180 \
         ! appsink name=out sync=false"
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let mut previous: Option<Vec<u8>> = None;
    // Per whole second of the file: (frames, new pictures).
    let mut seconds: Vec<(u32, u32)> = Vec::new();
    let mut runs = std::collections::BTreeMap::<u32, u32>::new();
    let mut run = 0u32;
    while let Ok(sample) = sink.pull_sample() {
        let buffer = sample.buffer().unwrap();
        let pts = buffer.pts().map_or(0.0, |t| t.nseconds() as f64 / 1e9);
        let map = buffer.map_readable().unwrap();
        let new = previous
            .as_ref()
            .is_none_or(|before| before.iter().zip(map.iter()).any(|(a, b)| a.abs_diff(*b) > 12));
        previous = Some(map.to_vec());
        if pts < skip {
            continue;
        }
        let second = (pts - skip) as usize;
        if seconds.len() <= second {
            seconds.resize(second + 1, (0, 0));
        }
        seconds[second].0 += 1;
        if new {
            seconds[second].1 += 1;
            *runs.entry(run).or_default() += 1;
            run = 0;
        } else {
            run += 1;
        }
    }
    pipeline.set_state(gst::State::Null).unwrap();
    // The last second is partial.
    seconds.pop();
    for (index, (frames, new)) in seconds.iter().enumerate() {
        println!("{:>3} s: {frames:>4} frames, {new:>4} new", index + 1);
    }
    let count = seconds.len().max(1) as f64;
    let frames = seconds.iter().map(|s| f64::from(s.0)).sum::<f64>() / count;
    let new = seconds.iter().map(|s| f64::from(s.1)).sum::<f64>() / count;
    println!("mean: {frames:.1} frames/s, {new:.1} new pictures/s");
    println!("repeats before a new picture (count): {runs:?}");
}
