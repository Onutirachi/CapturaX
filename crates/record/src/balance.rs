//! Maps a full-range YUV input to limited range (research R6 of the recording) with a table
//! applied on several threads (compatibility FR-015, research R7). GStreamer's `videobalance` does
//! the same on one thread, over 4 ms a frame at 2160p; the bytes here are the same as its own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use gst::prelude::*;
use gst_video::prelude::*;
use rayon::prelude::*;

/// The most threads a frame is split over: more are held back by the memory, not the processor.
const THREADS: usize = 8;
/// The rows a thread takes at once.
const ROWS: usize = 64;

/// The limited value of each full-range value.
struct Tables {
    luma: [u8; 256],
    chroma: [u8; 256],
}

/// Y 0–255 to 16–235 and chroma 0–255 to 16–240, rounded as `videobalance` does with contrast
/// 219/255, brightness 16·contrast/256 and saturation 224/255.
fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let contrast = 219.0 / 255.0;
        let brightness = 16.0 * contrast / 256.0;
        let saturation = 224.0 / 255.0;
        let table = |value: &dyn Fn(f64) -> f64| {
            std::array::from_fn(|n| value(n as f64).clamp(0.0, 255.0).round_ties_even() as u8)
        };
        Tables {
            luma: table(&|y| 16.0 + (y - 16.0) * contrast + brightness * 255.0),
            chroma: table(&|c| 128.0 + (c - 128.0) * saturation),
        }
    })
}

/// The threads of every recording and live, started with the first frame mapped.
fn threads() -> Option<&'static rayon::ThreadPool> {
    static POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        rayon::ThreadPoolBuilder::new()
            .num_threads(cores.min(THREADS))
            .thread_name(|n| format!("record-range-{n}"))
            .build()
            .inspect_err(|e| log::warn!("record: the range is mapped on one thread: {e}"))
            .ok()
    })
    .as_ref()
}

/// What a plane's bytes are, in turn.
#[derive(Clone, Copy)]
enum Bytes {
    Luma,
    Chroma,
    LumaChroma,
    ChromaLuma,
}

/// Each plane's bytes; none for a format that is not a YUV one taken from devices.
fn planes(format: gst_video::VideoFormat) -> Option<&'static [Bytes]> {
    use gst_video::VideoFormat as F;
    match format {
        F::Nv12 => Some(&[Bytes::Luma, Bytes::Chroma]),
        F::I420 => Some(&[Bytes::Luma, Bytes::Chroma, Bytes::Chroma]),
        F::Yuy2 => Some(&[Bytes::LumaChroma]),
        F::Uyvy => Some(&[Bytes::ChromaLuma]),
        _ => None,
    }
}

fn map_row(from: &[u8], to: &mut [u8], bytes: Bytes) {
    let Tables { luma, chroma } = tables();
    let (even, odd) = match bytes {
        Bytes::Luma => (luma, luma),
        Bytes::Chroma => (chroma, chroma),
        Bytes::LumaChroma => (luma, chroma),
        Bytes::ChromaLuma => (chroma, luma),
    };
    let (from, last) = from.as_chunks::<2>();
    let (to, last_to) = to.as_chunks_mut::<2>();
    for (from, to) in from.iter().zip(to) {
        to[0] = even[usize::from(from[0])];
        to[1] = odd[usize::from(from[1])];
    }
    if let ([from], [to]) = (last, last_to) {
        *to = even[usize::from(*from)];
    }
}

/// Up to [`ROWS`] rows of one plane, for one thread.
struct Share<'a> {
    from: &'a [u8],
    from_stride: usize,
    to: &'a mut [u8],
    to_stride: usize,
    bytes: Bytes,
}

impl Share<'_> {
    fn map(self) {
        // Rows are whole in both; what follows the picture in a row is padding.
        let row = self.from_stride.min(self.to_stride);
        let rows = self
            .to
            .chunks_mut(self.to_stride)
            .zip(self.from.chunks(self.from_stride));
        for (to, from) in rows {
            let len = row.min(to.len()).min(from.len());
            map_row(&from[..len], &mut to[..len], self.bytes);
        }
    }
}

/// `from`'s picture into `to`, which has the same format and size. The planes are shared out
/// together: on a loaded PC each wait for the last thread costs more than the mapping.
fn map_frame(
    from: &gst_video::VideoFrameRef<&gst::BufferRef>,
    to: &mut gst_video::VideoFrameRef<&mut gst::BufferRef>,
    planes: &[Bytes],
) -> Result<(), gst::glib::BoolError> {
    let to_strides: Vec<usize> = to.plane_stride().iter().map(|s| s.unsigned_abs() as usize).collect();
    let mut shares = Vec::new();
    for (n, (to, bytes)) in to.planes_data_mut().into_iter().zip(planes).enumerate() {
        let from_stride = from.plane_stride()[n].unsigned_abs() as usize;
        let to_stride = to_strides[n];
        let data = from.plane_data(n as u32)?;
        let parts = to.chunks_mut(to_stride * ROWS).zip(data.chunks(from_stride * ROWS));
        shares.extend(parts.map(|(to, from)| Share {
            from,
            from_stride,
            to,
            to_stride,
            bytes: *bytes,
        }));
    }
    match threads() {
        Some(pool) => pool.install(|| shares.into_par_iter().for_each(Share::map)),
        None => shares.into_iter().for_each(Share::map),
    }
    Ok(())
}

/// The mapping on an input's pad: on while the input is in full range.
pub(crate) struct Balance {
    full: Arc<AtomicBool>,
}

impl Balance {
    /// Maps the frames leaving `pad`, all described by `info`, while [`set_full`](Self::set_full)
    /// says so; an RGB input is never mapped (`videoconvert` does its range).
    pub(crate) fn on(pad: &gst::Pad, info: gst_video::VideoInfo) -> Result<Balance, gst::glib::BoolError> {
        let full = Arc::new(AtomicBool::new(false));
        let Some(planes) = planes(info.format()) else {
            return Ok(Balance { full });
        };
        // Reused frames: memory new at every frame costs more than the mapping.
        let pool = gst_video::VideoBufferPool::new();
        let mut config = pool.config();
        config.set_params(Some(&info.to_caps()?), info.size() as u32, 2, 0);
        pool.set_config(config)?;
        pool.set_active(true)?;
        let pool = Pool(pool);
        let on = full.clone();
        pad.add_probe(gst::PadProbeType::BUFFER, move |pad, probe| {
            if !on.load(Ordering::Relaxed) {
                return gst::PadProbeReturn::Ok;
            }
            let Some(gst::PadProbeData::Buffer(buffer)) = &mut probe.data else {
                return gst::PadProbeReturn::Ok;
            };
            match mapped(buffer, &info, &pool.0, planes) {
                Ok(new) => {
                    *buffer = new;
                    gst::PadProbeReturn::Ok
                }
                Err(e) => {
                    if let Some(element) = pad.parent_element() {
                        gst::element_error!(element, gst::StreamError::Failed, ["range not mapped: {e}"]);
                    }
                    gst::PadProbeReturn::Drop
                }
            }
        });
        Ok(Balance { full })
    }

    /// Whether the input is in full range, from the next frame on.
    pub(crate) fn set_full(&self, full: bool) {
        self.full.store(full, Ordering::Relaxed);
    }
}

/// An active pool, stopped with its pad.
struct Pool(gst_video::VideoBufferPool);

impl Drop for Pool {
    fn drop(&mut self) {
        let _ = self.0.set_active(false);
    }
}

/// A limited-range copy of `buffer`, whose memory the preview may be reading.
fn mapped(
    buffer: &gst::Buffer,
    info: &gst_video::VideoInfo,
    pool: &gst_video::VideoBufferPool,
    planes: &[Bytes],
) -> Result<gst::Buffer, gst::glib::BoolError> {
    let mut new = pool
        .acquire_buffer(None)
        .map_err(|e| gst::glib::bool_error!("no memory for the frame: {e}"))?;
    let target = new.make_mut();
    buffer.copy_into(
        target,
        gst::BufferCopyFlags::FLAGS | gst::BufferCopyFlags::TIMESTAMPS,
        ..,
    )?;
    let from = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, info)?;
    let mut to = gst_video::VideoFrameRef::from_buffer_ref_writable(target, info)?;
    map_frame(&from, &mut to, planes)?;
    drop(to);
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `buffer` through `element`, in `info`'s caps.
    fn through(element: &gst::Element, buffer: &gst::Buffer, info: &gst_video::VideoInfo) -> gst::Buffer {
        let pipeline = gst::Pipeline::new();
        let source = gst_app::AppSrc::builder()
            .caps(&info.to_caps().unwrap())
            .format(gst::Format::Time)
            .build();
        let sink = gst_app::AppSink::builder().sync(false).build();
        let chain = [source.upcast_ref(), element, sink.upcast_ref()];
        pipeline.add_many(chain).unwrap();
        gst::Element::link_many(chain).unwrap();
        pipeline.set_state(gst::State::Playing).unwrap();
        source.push_buffer(buffer.clone()).unwrap();
        let sample = sink.try_pull_sample(gst::ClockTime::from_seconds(5)).expect("a frame");
        pipeline.set_state(gst::State::Null).unwrap();
        sample.buffer_owned().unwrap()
    }

    /// A frame with every value in every plane.
    fn frame(info: &gst_video::VideoInfo) -> gst::Buffer {
        let bytes: Vec<u8> = (0..info.size()).map(|n| (n * 7 + n / 256) as u8).collect();
        let mut buffer = gst::Buffer::from_slice(bytes);
        buffer.get_mut().unwrap().set_pts(gst::ClockTime::from_mseconds(40));
        buffer
    }

    /// The picture's bytes, without the rows' padding.
    fn picture(buffer: &gst::Buffer, info: &gst_video::VideoInfo) -> Vec<u8> {
        let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, info).unwrap();
        let (width, half) = (info.width() as usize, info.width().div_ceil(2) as usize);
        let rows: &[usize] = match info.format() {
            gst_video::VideoFormat::Nv12 => &[width, half * 2],
            gst_video::VideoFormat::I420 => &[width, half, half],
            _ => &[half * 4],
        };
        let mut picture = Vec::new();
        for (n, len) in rows.iter().enumerate() {
            let stride = frame.plane_stride()[n] as usize;
            let height = if n == 0 {
                info.height()
            } else {
                info.height().div_ceil(2)
            } as usize;
            let data = frame.plane_data(n as u32).unwrap();
            for y in 0..height {
                picture.extend_from_slice(&data[y * stride..y * stride + len]);
            }
        }
        picture
    }

    #[test]
    fn the_bytes_are_those_of_videobalance() {
        gst::init().unwrap();
        use gst_video::VideoFormat as F;
        for format in [F::Nv12, F::I420, F::Yuy2, F::Uyvy] {
            // One smaller than a thread's share, one with padded rows, one split over threads.
            for (width, height) in [(320, 48), (854, 480), (1920, 1080)] {
                let info = gst_video::VideoInfo::builder(format, width, height).build().unwrap();
                let contrast = 219.0 / 255.0;
                let balance = gst::ElementFactory::make("videobalance")
                    .property("contrast", contrast)
                    .property("brightness", 16.0 * contrast / 256.0)
                    .property("saturation", 224.0 / 255.0)
                    .build()
                    .unwrap();
                let input = frame(&info);
                let expected = through(&balance, &input, &info);

                let pass = gst::ElementFactory::make("identity").build().unwrap();
                let ours = Balance::on(&pass.static_pad("src").unwrap(), info.clone()).unwrap();
                ours.set_full(true);
                let got = through(&pass, &input, &info);
                assert!(
                    picture(&got, &info) == picture(&expected, &info),
                    "{format:?} {width}x{height}"
                );
                assert_eq!(got.pts(), input.pts());
                assert!(
                    picture(&input, &info) != picture(&got, &info),
                    "the input is not changed"
                );
            }
        }
    }

    #[test]
    fn a_limited_or_rgb_input_is_not_copied() {
        gst::init().unwrap();
        for (format, full) in [
            (gst_video::VideoFormat::Nv12, false),
            (gst_video::VideoFormat::Bgrx, true),
        ] {
            let info = gst_video::VideoInfo::builder(format, 320, 48).build().unwrap();
            let pass = gst::ElementFactory::make("identity").build().unwrap();
            let ours = Balance::on(&pass.static_pad("src").unwrap(), info.clone()).unwrap();
            ours.set_full(full);
            let input = frame(&info);
            let got = through(&pass, &input, &info);
            let memory = |buffer: &gst::Buffer| buffer.map_readable().unwrap().as_ptr();
            assert_eq!(memory(&got), memory(&input), "{format:?}");
        }
    }

    /// `cargo test --release -p capturax-record --lib balance -- --ignored --nocapture`
    #[test]
    #[ignore = "measures the time of a 2160p frame"]
    fn time_a_frame() {
        gst::init().unwrap();
        use gst_video::VideoFormat as F;
        for format in [F::Nv12, F::I420, F::Yuy2, F::Uyvy] {
            let info = gst_video::VideoInfo::builder(format, 3840, 2160).build().unwrap();
            let pool = gst_video::VideoBufferPool::new();
            let mut config = pool.config();
            config.set_params(Some(&info.to_caps().unwrap()), info.size() as u32, 2, 0);
            pool.set_config(config).unwrap();
            pool.set_active(true).unwrap();
            let input = frame(&info);
            let mut times: Vec<_> = (0..300)
                .map(|_| {
                    let start = std::time::Instant::now();
                    mapped(&input, &info, &pool, planes(format).unwrap()).unwrap();
                    start.elapsed()
                })
                .collect();
            times.sort();
            println!("{format:?}: median {:?}, 99 % {:?}", times[150], times[297]);
            pool.set_active(false).unwrap();
        }
    }
}
