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

pub struct Track { pub title: String, pub volume: f32 }   // 0.0–1.0
pub struct Plan {
    pub path: PathBuf,
    pub width: u32, pub height: u32, pub fps: u32,
    pub input_range: capture::Range,
    pub encoder: Encoder, pub bitrate_kbps: u32,
    /// Index 0 is System when on; the mix ("Mix") is made by the pipeline, first in the file.
    pub sources: Vec<Track>,
    /// Windows System: summed from parts (research R10).
    pub system_parts: bool,
}

pub enum RecordEvent {
    Started,
    /// The file's current size, every second.
    Size(u64),
    Failed(RecordError),            // EncoderFailed, DiskFull, NotWritable, Other(String)
    /// EOS reached: the file is a finished MP4.
    Finished,
}

pub struct Recorder { /* the pipeline and its feeder */ }
impl Recorder {
    pub fn start(plan: Plan, on_event: impl Fn(RecordEvent) + Send + Sync + 'static) -> Result<Recorder, RecordError>;
    /// Video in: a raw or D3D12 buffer from a tap, with its capture time (research R1, R2, R8).
    pub fn video(&self) -> VideoInput;            // Clone + Send; push(buffer, captured)
    /// Audio in: 48 kHz stereo f32, already on the monotonic clock (research R2).
    pub fn audio(&self, source: usize) -> AudioInput;   // push(samples, pts); for System parts,
                                                        // add_part(id) / remove_part(id)
    pub fn set_volume(&self, source: usize, volume: f32);   // FR-022
    /// The next frame before the encoder, downloaded (FR-036, research R18).
    pub fn still(&self, on_still: impl FnOnce(capture::Still) + Send + 'static);
    /// EOS; `Finished` follows (FR-028: within 2 s).
    pub fn stop(&self);
    pub fn stats(&self) -> RecordStats;           // contracts/stats.md
}

/// FR-028, research R3: copies a stopped recording into a plain MP4 without re-encoding (track
/// titles kept) through `.<name>.part` in the same folder, then replaces it. Refused before it
/// starts when the free space is below the file's size. Dropping the handle cancels it and
/// deletes the part file; the recorded file always stays playable.
pub fn copy_to_plain(path: &Path, on_done: impl FnOnce(Result<(), RecordError>) + Send + 'static)
    -> Result<CopyHandle, RecordError>;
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

pub enum ScreenSource {
    /// Windows: `d3d12screencapturesrc capture-api=wgc` (research R7).
    Monitor { handle: u64 },
    /// `title_bar`: the whole window (FR-011a); else its client area.
    Window { handle: u64, title_bar: bool },
    /// Linux: `pipewiresrc` on the portal's fd and node (research R9).
    Portal { fd: RawFd, node: u32 },
}
pub enum ScreenEvent { Playing { width: u32, height: u32, fps: u32 }, Lost /* closed or left */, Error(String) }

/// A screen, window or portal capture, scaled with borders to `width × height` NV12 (research
/// R7, R9). Taps as a `Session`.
pub struct ScreenSession { /* … */ }
impl ScreenSession {
    pub fn open(source: ScreenSource, width: u32, height: u32, fps: u32,
                on_event: impl Fn(ScreenEvent) + Send + Sync + 'static) -> ScreenSession;
    pub fn tap(&self, depth: u32, on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static) -> Tap;
    /// Frames in system memory for View in preview (research R17).
    pub fn view(&self, on_frame: impl Fn(Frame) + Send + Sync + 'static) -> Tap;
    pub fn close(&self);
}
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
