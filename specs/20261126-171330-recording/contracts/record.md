# Contract: Recording Crate and Capture Additions

## `crates/record` (new: `capturax-record`)

Encoding and muxing through GStreamer. No OS calls (constitution IV): handles come in as
integers from the app, which gets them from `crates/platform`.

```rust
pub enum Codec { H264, Hevc, Av1 }
pub enum Vendor { Nvidia, Amd, Intel, Software }
pub struct Encoder { pub codec: Codec, pub element: &'static str, pub vendor: Vendor }

/// Validates the encoders on a worker (research R4); `preferred` is the presenting GPU's
/// vendor. Calls `on_ready` once with the validated encoders.
pub fn probe_encoders(preferred: Option<Vendor>, on_ready: impl FnOnce(Vec<Encoder>) + Send + 'static);
/// The table: one per format by research R4's order rule.
pub fn order(validated: &[Encoder], preferred: Option<Vendor>) -> Vec<Encoder>;
/// An encoder that failed at Start leaves the validated list for the rest of the run; `order`
/// then puts the next one in its place (research R4).
pub fn mark_failed(validated: &mut Vec<Encoder>, element: &str);
/// Variable bitrate with a 1.5× maximum, GOP = fps, the element's preset (research R4).
pub fn configure(encoder: &gst::Element, bitrate_kbps: u32, fps: u32);

/// Research R5.
pub fn auto_bitrate_kbps(codec: Codec, height: u32, fps: u32) -> u32;
pub fn gb_per_hour(video_kbps: u32, audio_tracks: u32) -> f64;
/// FR-028: "CapturaX 2026-12-01 15-33-08.mp4", " (2)" when taken.
pub fn file_name(now: LocalTime, exists: impl Fn(&str) -> bool) -> String;

pub struct Track {
    pub title: String,
    pub volume: f32,   // 0.0–1.0
    /// Summed from parts (Windows System and apps, Linux apps; research R10, R11): the source's
    /// own `audiomixer` with a live silence, so the track runs while no part plays.
    pub parts: bool,
}
pub struct Plan {
    pub path: PathBuf,
    pub width: u32, pub height: u32, pub fps: u32,
    /// The format the video input pushes (NV12 for D3D12).
    pub input_format: capture::PixelFormat,
    /// `System` (a device's tap; mapped to limited range here) or `D3d12` (a screen session's
    /// tap: NV12 in D3D12 memory, already sized and limited; downloaded and converted only for an
    /// encoder whose sink takes no D3D12 memory: AMF and software, probe P2).
    pub input_memory: InputMemory,
    pub input_range: capture::Range,
    pub encoder: Encoder, pub bitrate_kbps: u32,
    /// Index 0 is System when on; the mix ("Mix") is made by the pipeline, first in the file.
    pub sources: Vec<Track>,
}

pub enum RecordEvent {
    /// The first frame came out of the encoder (an encoder that fails on its first frame gives
    /// `Failed(EncoderFailed)` instead).
    Started,
    /// The file's current size, every second.
    Size(u64),
    /// The pipeline stopped; the file keeps every fragment written. No `Finished` follows.
    Failed(RecordError),            // EncoderFailed, DiskFull, NotWritable, Other(String)
    /// EOS reached: the file is a finished (fragmented) MP4, ready for `copy_to_plain`.
    Finished,
}

pub struct RecordStats { pub video: feeder::Counts /* pushed, repeated, dropped */, pub queue: u64, pub size: u64 }

pub struct Recorder { /* the pipeline and its feeder */ }
impl Recorder {
    /// A file that cannot be created is refused here (`NotWritable`).
    pub fn start(plan: Plan, on_event: impl Fn(RecordEvent) + Send + Sync + 'static) -> Result<Recorder, RecordError>;
    /// Time zero of every pts: the pipeline's base time on the monotonic clock (research R2).
    pub fn zero(&self) -> Instant;
    /// Video in: a buffer from a tap, with its capture time (research R1, R2, R8).
    pub fn video(&self) -> VideoInput;            // Clone + Send; push(buffer, captured)
    /// Audio in: 48 kHz stereo f32 with its pts in ns since `zero()` (the follower's output,
    /// research R2); none past the last source.
    pub fn audio(&self, source: usize) -> Option<AudioInput>;   // Clone + Send; push(samples, pts)
    pub fn set_volume(&self, source: usize, volume: f32);   // FR-022, from the next buffer
    /// The next frame going into the encoder, downloaded and converted to sRGB (FR-036, research
    /// R18; T063); None when no frame comes within 1 s (the recording ended).
    pub fn still(&self, on_still: impl FnOnce(Option<capture::Still>) + Send + 'static);
    /// Halts the feeder and sends EOS into every `appsrc`; `Finished` follows (FR-028: within 2 s).
    pub fn stop(&self);
    pub fn stats(&self) -> RecordStats;           // contracts/stats.md
}
// Dropping a Recorder without `stop()` keeps every fragment written (F22).

/// A parts source's parts (`Track::parts`; ignored on a single-stream input, whose `push` a parts
/// input ignores in turn). A part is an `appsrc` into the source's mixer, added and released while
/// playing.
impl AudioInput {
    pub fn add_part(&self, id: u64);                       // an id in use, or after stop(): ignored
    pub fn push_part(&self, id: u64, samples: &[f32], pts: u64);   // as push; unknown id ignored
    /// What the part pushed is still mixed; its input is released once the mixer drained it.
    pub fn remove_part(&self, id: u64);
}

/// FR-028, research R3: copies a stopped recording into a plain MP4 without re-encoding (track
/// order and titles kept) through `part_path(path)` (`.<name>.part` in the same folder), then
/// replaces it. Refused (`DiskFull`) before it starts when `free_bytes` (the folder's free space,
/// from `platform::files::free_space`: this crate makes no OS calls) is below the file's size.
/// Dropping the handle cancels it and deletes the part file (`on_done` is then not called); on
/// an error the part file is deleted too. The recorded file always stays playable.
pub fn copy_to_plain(path: &Path, free_bytes: Option<u64>,
                     on_done: impl FnOnce(Result<(), RecordError>) + Send + 'static)
    -> Result<CopyHandle, RecordError>;
pub fn part_path(path: &Path) -> PathBuf;
```

## `crates/capture` additions

```rust
impl Session {
    /// Adds a branch after the decoder (research R1); `on_buffer` gets the device's buffers and
    /// their capture time on a streaming thread. Removed by dropping the `Tap`.
    pub fn tap(&self, depth: u32, on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static) -> Tap;
    /// The preview branch stops presenting (no frame callbacks) but the pipeline keeps running.
    pub fn set_presenting(&self, presenting: bool);
}

/// A tap's branch (research R1). Dropping it unlinks and removes the branch, waiting for a
/// callback that is running.
pub struct Tap { /* … */ }
impl Tap {
    /// Buffers its leaky queue dropped (the `[record]` line's `tapdrop`, contracts/stats.md).
    pub fn dropped(&self) -> u64;
}

pub enum ScreenSource {
    /// Windows: `d3d12screencapturesrc capture-api=wgc` (research R7).
    Monitor { handle: u64 },
    /// `title_bar`: the whole window (FR-011a); else its client area.
    Window { handle: u64, title_bar: bool },
    /// Linux: `pipewiresrc` on the portal's fd (the raw descriptor) and node (research R9). The
    /// variant exists everywhere (no platform condition in `crates/capture`); elsewhere the session
    /// reports `Error` (no `pipewiresrc`). The cast stays open for the whole session.
    Portal { fd: i32, node: u32 },
}
/// `Playing`: the source's own size and rate, once. `Lost`: a window closed (EOS, probe P3), or a
/// screen that gave frames errored (its monitor left the topology). `Error`: anything else. One of
/// `Lost`/`Error` at most; nothing after `close()`.
pub enum ScreenEvent { Playing { width: u32, height: u32, fps: u32 }, Lost, Error(String) }

/// A screen, window or portal capture, scaled with borders to `width × height` NV12 in limited
/// range (research R7, R9): on Windows in D3D12 memory (`InputMemory::D3d12`), from the portal in
/// system memory (`InputMemory::System`), its rate the stream's own (`fps` is Windows'). A portal
/// source that changes size is restarted (research R9). Taps as a `Session` (the tap code is
/// shared, `crates/capture/src/tap.rs`). `output_caps(width, height)` gives the Windows caps.
pub struct ScreenSession { /* … */ }
impl ScreenSession {
    /// `session`: the number in the log and in T043's viewed frames.
    pub fn open(source: ScreenSource, width: u32, height: u32, fps: u32, session: u64,
                on_event: impl Fn(ScreenEvent) + Send + Sync + 'static) -> ScreenSession;
    pub fn tap(&self, depth: u32, on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static) -> Tap;
    /// Frames in system memory for View in preview (research R17).
    pub fn view(&self, on_frame: impl Fn(Frame) + Send + Sync + 'static) -> Tap;
    pub fn close(&self);
}

/// A tapped buffer of a portal session opened at `width × height` (system memory, NV12, limited)
/// as a still image: the Linux card's image (T042). None when it cannot be mapped as such.
pub fn still_of(buffer: &gst::Buffer, width: u32, height: u32) -> Option<Still>;
```

## `crates/audio` additions

```rust
/// Fits a source's real rate to the monotonic clock and resamples it to 48 kHz stereo
/// (research R2). Pure: tested with synthetic drift and jitter.
pub struct Follower { /* … */ }
impl Follower {
    pub fn new(input: Format) -> Follower;
    /// Returns the output samples and their pts (ns on the monotonic clock).
    pub fn push(&mut self, samples: &[f32], captured_ns: u64, out: &mut Vec<f32>) -> Option<u64>;
    pub fn ratio(&self) -> f64;                  // stats
}
```
