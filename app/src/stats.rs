//! Presentation statistics (spec FR-005, contracts/stats.md): counted by the video thread, printed
//! once per second with `--stats`. The second's summary (presented frames, measured latency) is
//! kept always, for the bubbles (FR-016). The preview audio's lines are written here too; their
//! numbers come from the bridge (`services/audio.rs`).

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use ::audio::bridge::BridgeStats;
use capture::{Matrix, Mode, PixelFormat, Range};
use platform::audio::StreamMode;

/// The `[present]` header: printed when the video thread starts and when the presentation changes.
pub fn header(backend: &str, mode: &str, adapter: &str, surface: (u32, u32)) -> String {
    format!(
        "[present] backend={backend} mode={mode} adapter=\"{adapter}\" surface={}x{}",
        surface.0, surface.1
    )
}

/// The open source, for its `[source]` line.
#[derive(Debug, Clone)]
pub struct Source {
    pub device: String,
    pub id: String,
    pub mode: Mode,
    /// What the session plays, once the device accepted the format.
    pub playing: Option<(PixelFormat, Matrix)>,
}

impl Source {
    /// The `[source]` line with the range in use (`auto`: inferred), once the source plays.
    pub fn line(&self, range: Range, auto: bool) -> Option<String> {
        let (format, matrix) = self.playing?;
        Some(format!(
            "[source] device=\"{}\" id=\"{}\" mode={}x{}@{} format={} matrix={} range={}{}",
            self.device,
            self.id,
            self.mode.width,
            self.mode.height,
            capture::mode::rate_text(self.mode.fps),
            format.name(),
            match matrix {
                Matrix::Bt601 => "bt601",
                Matrix::Bt709 => "bt709",
            },
            match range {
                Range::Full => "full",
                Range::Limited => "limited",
            },
            if auto { "(auto)" } else { "" },
        ))
    }
}

/// One second of presented video, for the frame rate and latency bubbles (FR-016).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    /// Presents with a new video frame.
    pub presented: u32,
    /// Median of captured → presented, in ms; `None` without frames (research R11).
    pub latency_ms: Option<f64>,
}

impl Summary {
    pub const EMPTY: Self = Self {
        presented: 0,
        latency_ms: None,
    };
}

/// What a second gives: its summary and, with `--stats`, its `[loop]` line.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub summary: Summary,
    pub line: Option<String>,
}

/// Counts one second of the video thread's work: the summary always, the rest of the `[loop]`
/// line only with `--stats` (no work per frame for it otherwise, FR-015).
pub struct Stats {
    /// The `[loop]` line is produced (`--stats`).
    lines: bool,
    start: Instant,
    second_start: Instant,
    received: u32,
    presented: u32,
    replaced: u32,
    /// Frame ready → present returned, in ms, for the presents of this second.
    ready_ms: Vec<f64>,
    /// The last present with a new frame; kept across seconds so a gap spanning two is counted.
    last_present: Option<Instant>,
    gap_ms: Option<f64>,
    ui: u32,
    ui_ms: Vec<f64>,
    /// Each UI image's upload on the video thread (preview extras research R9).
    up_ms: Vec<f64>,
    moves: u32,
    /// Captured → presented, in ms, for the presents of this second.
    latency_ms: Vec<f64>,
    /// Presents that repeated the last frame (Follow the monitor, T047).
    repeated: u32,
    /// Ambient light updates (preview extras research R1).
    glow: u32,
    /// The last summary had frames: one more report is due to tell they stopped.
    had_frames: bool,
}

impl Stats {
    pub fn new(now: Instant, lines: bool) -> Self {
        Self {
            lines,
            start: now,
            second_start: now,
            received: 0,
            presented: 0,
            replaced: 0,
            ready_ms: Vec::new(),
            last_present: None,
            gap_ms: None,
            ui: 0,
            ui_ms: Vec::new(),
            up_ms: Vec::new(),
            moves: 0,
            latency_ms: Vec::new(),
            repeated: 0,
            glow: 0,
            had_frames: false,
        }
    }

    /// Frames received from the source (`count`, since the video thread last looked).
    pub fn received(&mut self, count: u32) {
        self.received += count;
    }

    /// Frames replaced in the inbox before being presented.
    pub fn replaced(&mut self, count: u32) {
        self.replaced += count;
    }

    /// A present with a new video frame returned at `now`; the frame was captured at `captured`
    /// and ready at `ready`.
    pub fn presented(&mut self, captured: Instant, ready: Instant, now: Instant) {
        self.presented += 1;
        self.latency_ms.push(ms(now.saturating_duration_since(captured)));
        if !self.lines {
            return;
        }
        self.ready_ms.push(ms(now.saturating_duration_since(ready)));
        if let Some(last) = self.last_present.replace(now) {
            let gap = ms(now.saturating_duration_since(last));
            self.gap_ms = Some(self.gap_ms.map_or(gap, |g| g.max(gap)));
        }
    }

    /// A present that repeated the last frame (Follow the monitor, research R9).
    pub fn repeated(&mut self) {
        self.repeated += 1;
    }

    /// An ambient light update ran after a present (preview extras research R1).
    pub fn glow_updated(&mut self) {
        self.glow += 1;
    }

    /// A UI image handed to the video thread, drawn and copied in `draw_ms`, uploaded in
    /// `upload_ms`.
    pub fn ui_image(&mut self, draw_ms: f64, upload_ms: f64) {
        if self.lines {
            self.ui += 1;
            self.ui_ms.push(draw_ms);
            self.up_ms.push(upload_ms);
        }
    }

    /// Window move events (`count`, since the video thread last looked).
    pub fn window_moved(&mut self, count: u32) {
        self.moves += count;
    }

    /// When the next report is due, if one is wanted: always with `--stats`, else while frames
    /// are presented and once after they stop.
    pub fn next_report(&self) -> Option<Instant> {
        (self.lines || self.presented > 0 || self.had_frames).then(|| self.second_start + Duration::from_secs(1))
    }

    /// The second's report once a second has passed since the last one, then starts the next
    /// second.
    pub fn report(&mut self, now: Instant) -> Option<Report> {
        if now < self.second_start + Duration::from_secs(1) {
            return None;
        }
        let latency = median_max(&mut self.latency_ms);
        let summary = Summary {
            presented: self.presented,
            latency_ms: latency.map(|(median, _)| median),
        };
        self.had_frames = summary.presented > 0;
        let line = self.lines.then(|| self.line(now, latency));
        self.second_start = now;
        self.received = 0;
        self.presented = 0;
        self.replaced = 0;
        self.ready_ms.clear();
        self.gap_ms = None;
        self.ui = 0;
        self.ui_ms.clear();
        self.up_ms.clear();
        self.moves = 0;
        self.latency_ms.clear();
        self.repeated = 0;
        self.glow = 0;
        Some(Report { summary, line })
    }

    fn line(&mut self, now: Instant, latency: Option<(f64, f64)>) -> String {
        let mut line = String::with_capacity(120);
        let _ = write!(
            line,
            "[loop] t={} recv={} pres={} repl={} ready_ms={} gap_ms={} ui={} ui_ms={} moves={} \
             lat_ms={} rep={} glow={} up_ms={}",
            now.saturating_duration_since(self.start).as_secs(),
            self.received,
            self.presented,
            self.replaced,
            median_max_text(median_max(&mut self.ready_ms)),
            self.gap_ms.map_or("-".to_string(), |g| format!("{g:.1}")),
            self.ui,
            median_max_text(median_max(&mut self.ui_ms)),
            self.moves,
            median_max_text(latency),
            self.repeated,
            self.glow,
            median_max_text(median_max(&mut self.up_ms)),
        );
        line
    }
}

/// One side of the open audio session as its last `Opened` said, for the `[audio-source]` line.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioSide {
    /// The endpoint's name as the app shows it.
    pub name: String,
    pub mode: StreamMode,
    pub format: platform::audio::Format,
    pub period_ms: f64,
    /// What the stream reports; None when it does not say.
    pub latency_ms: Option<f64>,
}

/// The `[audio-source]` line (preview audio contracts/stats.md): printed once both sides opened
/// and again when a side reopens.
pub fn audio_source(session: u64, input: &AudioSide, output: &AudioSide) -> String {
    format!(
        "[audio-source] session={session} input=\"{}\" in_mode={} in_format={} in_period_ms={:.2} \
         output=\"{}\" out_mode={} out_format={} out_period_ms={:.2} out_latency_ms={}",
        input.name,
        input.mode,
        input.format,
        input.period_ms,
        output.name,
        output.mode,
        output.format,
        output.period_ms,
        output.latency_ms.map_or("-".to_string(), |l| format!("{l:.1}")),
    )
}

/// The `[audio]` line of second `t`; `stats` is None while no bridge plays (no `wait_ms`).
pub fn audio_line(t: u64, stats: Option<BridgeStats>) -> String {
    let stats_or_zero = stats.unwrap_or_default();
    format!(
        "[audio] t={t} wait_ms={} rate_ppm={:+.0} gap_ms={:.1} drop_ms={:.1}",
        median_max_text(stats.map(|s| (s.wait_ms_median, s.wait_ms_max))),
        stats_or_zero.rate_ppm,
        stats_or_zero.gap_ms,
        stats_or_zero.drop_ms,
    )
}

/// How often the `[record]` line is printed (recording contracts/stats.md).
pub const RECORD_PERIOD: Duration = Duration::from_secs(5);

/// What the `[record]` line tells of a recording's plan, fixed at Start.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordPlan {
    /// `device`, `screen`, `window` or `portal`.
    pub src: &'static str,
    /// The encoder element.
    pub enc: &'static str,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub kbps: u32,
    /// The sources' track titles, in track order; the mix comes before them when there is one.
    pub tracks: Vec<String>,
}

impl RecordPlan {
    pub fn new(src: &'static str, plan: &record::pipeline::Plan) -> Self {
        Self {
            src,
            enc: plan.encoder.element,
            width: plan.width,
            height: plan.height,
            fps: plan.fps,
            kbps: plan.bitrate_kbps,
            tracks: plan.sources.iter().map(|track| track.title.clone()).collect(),
        }
    }
}

/// What is measured of a recording when its line is due.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordSample {
    pub elapsed: Duration,
    /// The feeder's and the encoder queue's numbers, the file's size.
    pub recorder: record::pipeline::RecordStats,
    /// The frames the recording tap's leaky queue dropped since the start.
    pub tapdrop: u64,
    /// Each source's follower ratio, in track order; None for a source with no tap.
    pub ratios: Vec<Option<f64>>,
}

/// Paces the `[record]` line: every [`RECORD_PERIOD`] from the recording's start, with the
/// frames of the period (contracts/stats.md).
#[derive(Debug, Clone)]
pub struct RecordClock {
    next: Instant,
    /// The feeder's counts and the tap's drops at the last line.
    counts: record::feeder::Counts,
    tapdrop: u64,
}

impl RecordClock {
    pub fn new(now: Instant) -> Self {
        Self {
            next: now + RECORD_PERIOD,
            counts: record::feeder::Counts::default(),
            tapdrop: 0,
        }
    }

    pub fn next(&self) -> Instant {
        self.next
    }

    /// Whether a line is due at `now`.
    pub fn due(&self, now: Instant) -> bool {
        now >= self.next
    }

    /// The line of `sample`, then the next period starts.
    pub fn line(&mut self, now: Instant, plan: &RecordPlan, sample: &RecordSample) -> String {
        let video = sample.recorder.video;
        let pushed = video.pushed.saturating_sub(self.counts.pushed);
        let repeated = video.repeated.saturating_sub(self.counts.repeated);
        let tapdrop = sample.tapdrop.saturating_sub(self.tapdrop);
        self.counts = video;
        self.tapdrop = sample.tapdrop;
        // A late wake does not shift the lines; one long stall gives one line.
        while self.next <= now {
            self.next += RECORD_PERIOD;
        }
        format!(
            "[record] t={} src={} enc={} {}x{}@{} kbps={} pushed={} repeated={repeated} \
             tapdrop={tapdrop} queue={} size={}MB audio={}",
            crate::features::recording::logic::elapsed_text(sample.elapsed),
            plan.src,
            plan.enc,
            plan.width,
            plan.height,
            plan.fps,
            plan.kbps,
            pushed + repeated,
            sample.recorder.queue,
            (sample.recorder.size as f64 / 1e6).round(),
            audio_text(&plan.tracks, &sample.ratios),
        )
    }
}

/// What is measured of a live when its line is due (direct link contracts/stats.md).
#[derive(Debug, Clone, PartialEq)]
pub struct LiveSample {
    pub elapsed: Duration,
    /// The live pipeline's feeder and encoder queue (its `size` is not used).
    pub recorder: record::pipeline::RecordStats,
    /// The frames the live tap's leaky queue dropped since the start.
    pub tapdrop: u64,
    /// Each source's follower ratio, in mix order; None for a source with no tap.
    pub ratios: Vec<Option<f64>>,
    pub server: ::live::server::ServerStats,
}

/// Paces the `[live]` line: every [`RECORD_PERIOD`] from the live's start, with the frames,
/// chunks, bytes and skips of the period (direct link contracts/stats.md).
#[derive(Debug, Clone)]
pub struct LiveClock {
    next: Instant,
    last: Instant,
    counts: record::feeder::Counts,
    tapdrop: u64,
    server: ::live::server::ServerStats,
}

impl LiveClock {
    pub fn new(now: Instant) -> Self {
        Self {
            next: now + RECORD_PERIOD,
            last: now,
            counts: record::feeder::Counts::default(),
            tapdrop: 0,
            server: ::live::server::ServerStats::default(),
        }
    }

    pub fn next(&self) -> Instant {
        self.next
    }

    /// Whether a line is due at `now`.
    pub fn due(&self, now: Instant) -> bool {
        now >= self.next
    }

    /// The line of `sample`, then the next period starts. `plan` is the live pipeline's, as the
    /// recording's.
    pub fn line(&mut self, now: Instant, plan: &RecordPlan, sample: &LiveSample) -> String {
        let video = sample.recorder.video;
        let pushed = video.pushed.saturating_sub(self.counts.pushed);
        let repeated = video.repeated.saturating_sub(self.counts.repeated);
        let tapdrop = sample.tapdrop.saturating_sub(self.tapdrop);
        let chunks = sample.server.chunks.saturating_sub(self.server.chunks);
        let bytes = sample.server.bytes_out.saturating_sub(self.server.bytes_out);
        let skips = sample.server.skips.saturating_sub(self.server.skips);
        let secs = now.saturating_duration_since(self.last).as_secs_f64();
        let mbps = if secs > 0.0 {
            bytes as f64 * 8.0 / secs / 1e6
        } else {
            0.0
        };
        self.counts = video;
        self.tapdrop = sample.tapdrop;
        self.server = sample.server;
        self.last = now;
        while self.next <= now {
            self.next += RECORD_PERIOD;
        }
        format!(
            "[live] t={} src={} enc={} {}x{}@{} kbps={} pushed={} repeated={repeated} \
             tapdrop={tapdrop} queue={} chunks={chunks} out={mbps:.1}Mbps viewers={} skips={skips} audio={}",
            crate::features::recording::logic::elapsed_text(sample.elapsed),
            plan.src,
            plan.enc,
            plan.width,
            plan.height,
            plan.fps,
            plan.kbps,
            pushed + repeated,
            sample.recorder.queue,
            sample.server.viewers,
            audio_text(&plan.tracks, &sample.ratios),
        )
    }
}

/// `mix,"title":ratio,…` (the mix only when there are sources), `-` without audio.
fn audio_text(tracks: &[String], ratios: &[Option<f64>]) -> String {
    if tracks.is_empty() {
        return "-".into();
    }
    let mut text = String::from("mix");
    for (index, title) in tracks.iter().enumerate() {
        let ratio = ratios
            .get(index)
            .copied()
            .flatten()
            .map_or_else(|| "-".to_string(), |r| format!("{r:.6}"));
        let _ = write!(text, ",\"{title}\":{ratio}");
    }
    text
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

/// The median and the maximum, `None` without samples.
fn median_max(samples: &mut [f64]) -> Option<(f64, f64)> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_by(f64::total_cmp);
    let n = samples.len();
    let median = if n % 2 == 1 {
        samples[n / 2]
    } else {
        (samples[n / 2 - 1] + samples[n / 2]) / 2.0
    };
    Some((median, samples[n - 1]))
}

/// `median/max` with one decimal, `-/-` without samples.
fn median_max_text(value: Option<(f64, f64)>) -> String {
    value.map_or_else(|| "-/-".into(), |(median, max)| format!("{median:.1}/{max:.1}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn header_format() {
        assert_eq!(
            header("dx12", "mailbox", "NVIDIA GeForce RTX 5070 Ti", (1920, 1080)),
            "[present] backend=dx12 mode=mailbox adapter=\"NVIDIA GeForce RTX 5070 Ti\" surface=1920x1080"
        );
    }

    #[test]
    fn source_line() {
        let mut source = Source {
            device: "ezcap Live Gamer Ultra".into(),
            id: "mf:abc".into(),
            mode: Mode {
                width: 1920,
                height: 1080,
                fps: (60, 1),
                format: capture::mode::Format::Nv12,
            },
            playing: None,
        };
        assert_eq!(source.line(Range::Full, true), None);
        source.playing = Some((PixelFormat::Nv12, Matrix::Bt709));
        assert_eq!(
            source.line(Range::Full, true).unwrap(),
            "[source] device=\"ezcap Live Gamer Ultra\" id=\"mf:abc\" mode=1920x1080@60 format=NV12 matrix=bt709 range=full(auto)"
        );
        source.mode.fps = (60000, 1001);
        source.playing = Some((PixelFormat::Yuy2, Matrix::Bt601));
        assert_eq!(
            source.line(Range::Limited, false).unwrap(),
            "[source] device=\"ezcap Live Gamer Ultra\" id=\"mf:abc\" mode=1920x1080@59.94 format=YUY2 matrix=bt601 range=limited"
        );
    }

    /// The `[loop]` line of a report.
    fn line(report: Option<Report>) -> String {
        report.expect("a report").line.expect("a line")
    }

    #[test]
    fn empty_second() {
        let start = Instant::now();
        let mut stats = Stats::new(start, true);
        let report = stats.report(at(start, 1000)).unwrap();
        assert_eq!(report.summary, Summary::EMPTY);
        assert_eq!(
            report.line.unwrap(),
            "[loop] t=1 recv=0 pres=0 repl=0 ready_ms=-/- gap_ms=- ui=0 ui_ms=-/- moves=0 lat_ms=-/- rep=0 glow=0 up_ms=-/-"
        );
    }

    #[test]
    fn repeats_count_apart_from_new_frames_for_one_second() {
        let start = Instant::now();
        let mut stats = Stats::new(start, true);
        stats.presented(at(start, 10), at(start, 11), at(start, 12));
        stats.repeated();
        stats.repeated();
        let first = line(stats.report(at(start, 1000)));
        assert!(first.contains(" pres=1 "), "{first}");
        assert!(first.ends_with(" rep=2 glow=0 up_ms=-/-"), "{first}");
        assert!(line(stats.report(at(start, 2000))).ends_with(" rep=0 glow=0 up_ms=-/-"));
    }

    #[test]
    fn glow_updates_count_for_one_second() {
        let start = Instant::now();
        let mut stats = Stats::new(start, true);
        for _ in 0..60 {
            stats.glow_updated();
        }
        let first = line(stats.report(at(start, 1000)));
        assert!(first.ends_with(" rep=0 glow=60 up_ms=-/-"), "{first}");
        assert!(line(stats.report(at(start, 2000))).ends_with(" glow=0 up_ms=-/-"));
    }

    #[test]
    fn no_line_before_a_second() {
        let start = Instant::now();
        let mut stats = Stats::new(start, true);
        assert!(stats.report(at(start, 999)).is_none());
        assert!(stats.report(at(start, 1000)).is_some());
        assert!(stats.report(at(start, 1500)).is_none());
        assert_eq!(stats.next_report(), Some(at(start, 2000)));
    }

    #[test]
    fn full_line() {
        let start = Instant::now();
        let mut stats = Stats::new(start, true);
        stats.received(4);
        stats.replaced(1);
        // Captured → present: 4, 10, 6 ms; ready → present: 1, 3, 2 ms; presents at 10, 30,
        // 47 ms → longest gap 20 ms.
        stats.presented(at(start, 6), at(start, 9), at(start, 10));
        stats.presented(at(start, 20), at(start, 27), at(start, 30));
        stats.presented(at(start, 41), at(start, 45), at(start, 47));
        stats.ui_image(0.5, 0.1);
        stats.ui_image(1.5, 0.3);
        stats.window_moved(3);
        let report = stats.report(at(start, 1000)).unwrap();
        assert_eq!(
            report.summary,
            Summary {
                presented: 3,
                latency_ms: Some(6.0)
            }
        );
        assert_eq!(
            report.line.unwrap(),
            "[loop] t=1 recv=4 pres=3 repl=1 ready_ms=2.0/3.0 gap_ms=20.0 ui=2 ui_ms=1.0/1.5 moves=3 lat_ms=6.0/10.0 rep=0 glow=0 up_ms=0.2/0.3"
        );
    }

    #[test]
    fn median_of_even_and_odd_counts() {
        assert_eq!(median_max(&mut [4.0, 1.0, 3.0, 2.0]), Some((2.5, 4.0)));
        assert_eq!(median_max(&mut [5.0, 1.0, 9.0]), Some((5.0, 9.0)));
        assert_eq!(median_max(&mut []), None);
        assert_eq!(median_max_text(Some((0.25, 0.25))), "0.2/0.2");
        assert_eq!(median_max_text(None), "-/-");
    }

    #[test]
    fn gap_spans_seconds_and_counters_reset() {
        let start = Instant::now();
        let mut stats = Stats::new(start, true);
        stats.received(1);
        stats.presented(at(start, 980), at(start, 990), at(start, 990));
        stats.report(at(start, 1000)).unwrap();
        stats.presented(at(start, 1037), at(start, 1040), at(start, 1040));
        assert_eq!(
            line(stats.report(at(start, 2000))),
            "[loop] t=2 recv=0 pres=1 repl=0 ready_ms=0.0/0.0 gap_ms=50.0 ui=0 ui_ms=-/- moves=0 lat_ms=3.0/3.0 rep=0 glow=0 up_ms=-/-"
        );
    }

    #[test]
    fn audio_source_line() {
        use platform::audio::{Format, SampleFormat};
        let input = AudioSide {
            name: "Digital Audio Interface (ezcap Live Gamer Ultra)".into(),
            mode: StreamMode::Exclusive,
            format: Format {
                rate: 48000,
                channels: 2,
                sample: SampleFormat::I32,
            },
            period_ms: 3.0,
            latency_ms: Some(4.0),
        };
        let mut output = AudioSide {
            name: "Speakers (Logitech G533)".into(),
            mode: StreamMode::Shared,
            format: Format {
                rate: 48000,
                channels: 2,
                sample: SampleFormat::F32,
            },
            period_ms: 2.6667,
            latency_ms: Some(8.12),
        };
        assert_eq!(
            audio_source(3, &input, &output),
            "[audio-source] session=3 input=\"Digital Audio Interface (ezcap Live Gamer Ultra)\" \
             in_mode=exclusive in_format=48000/2/i32 in_period_ms=3.00 output=\"Speakers (Logitech G533)\" \
             out_mode=shared out_format=48000/2/f32 out_period_ms=2.67 out_latency_ms=8.1"
        );
        output.mode = StreamMode::SharedAfterInUse;
        output.latency_ms = None;
        let line = audio_source(3, &input, &output);
        assert!(line.contains(" out_mode=shared-in-use "), "{line}");
        assert!(line.ends_with(" out_latency_ms=-"), "{line}");
    }

    #[test]
    fn audio_line_with_and_without_a_bridge() {
        let stats = BridgeStats {
            wait_ms_median: 6.25,
            wait_ms_max: 7.94,
            rate_ppm: 41.6,
            gap_ms: 0.0,
            drop_ms: 2.5,
        };
        assert_eq!(
            audio_line(12, Some(stats)),
            "[audio] t=12 wait_ms=6.2/7.9 rate_ppm=+42 gap_ms=0.0 drop_ms=2.5"
        );
        let slow = BridgeStats {
            rate_ppm: -18.4,
            ..stats
        };
        assert!(audio_line(13, Some(slow)).contains(" rate_ppm=-18 "));
        assert_eq!(
            audio_line(14, None),
            "[audio] t=14 wait_ms=-/- rate_ppm=+0 gap_ms=0.0 drop_ms=0.0"
        );
    }

    fn record_plan(tracks: &[&str]) -> RecordPlan {
        RecordPlan {
            src: "device",
            enc: "nvh264enc",
            width: 1920,
            height: 1080,
            fps: 60,
            kbps: 12000,
            tracks: tracks.iter().map(|t| (*t).to_string()).collect(),
        }
    }

    fn record_sample(secs: u64, pushed: u64, repeated: u64, tapdrop: u64, size: u64) -> RecordSample {
        RecordSample {
            elapsed: Duration::from_secs(secs),
            recorder: record::pipeline::RecordStats {
                video: record::feeder::Counts {
                    pushed,
                    repeated,
                    dropped: 0,
                },
                queue: 1,
                size,
            },
            tapdrop,
            ratios: vec![Some(1.000_021), Some(0.999_987)],
        }
    }

    #[test]
    fn record_line_format() {
        let start = Instant::now();
        let mut clock = RecordClock::new(start);
        assert!(!clock.due(at(start, 4999)));
        assert!(clock.due(at(start, 5000)));
        let plan = record_plan(&["System", "HDMI (ezcap Live GAMER ULTRA)"]);
        let line = clock.line(at(start, 5000), &plan, &record_sample(300, 300, 0, 0, 451_200_000));
        assert_eq!(
            line,
            "[record] t=00:05:00 src=device enc=nvh264enc 1920x1080@60 kbps=12000 pushed=300 \
             repeated=0 tapdrop=0 queue=1 size=451MB audio=mix,\"System\":1.000021,\
             \"HDMI (ezcap Live GAMER ULTRA)\":0.999987"
        );
        assert_eq!(clock.next(), at(start, 10_000));
    }

    #[test]
    fn record_line_counts_the_period_and_repeats_are_pushed_frames() {
        let start = Instant::now();
        let mut clock = RecordClock::new(start);
        let plan = record_plan(&[]);
        clock.line(at(start, 5000), &plan, &record_sample(5, 300, 0, 1, 0));
        // 280 new frames and 20 repeats in the next period, 2 more drops by the tap.
        let line = clock.line(at(start, 10_000), &plan, &record_sample(10, 580, 20, 3, 2_400_000));
        assert!(
            line.contains(" pushed=300 repeated=20 tapdrop=2 queue=1 size=2MB audio=-"),
            "{line}"
        );
    }

    #[test]
    fn record_line_a_source_without_a_tap() {
        let start = Instant::now();
        let mut clock = RecordClock::new(start);
        let mut sample = record_sample(5, 0, 0, 0, 0);
        sample.ratios = vec![None];
        let line = clock.line(at(start, 5000), &record_plan(&["Mic"]), &sample);
        assert!(line.ends_with(" audio=mix,\"Mic\":-"), "{line}");
    }

    #[test]
    fn record_line_late_wake_keeps_the_period() {
        let start = Instant::now();
        let mut clock = RecordClock::new(start);
        let plan = record_plan(&[]);
        clock.line(at(start, 5300), &plan, &record_sample(5, 0, 0, 0, 0));
        assert_eq!(clock.next(), at(start, 10_000));
        // A stall past two periods gives one line, then the period goes on.
        clock.line(at(start, 21_000), &plan, &record_sample(21, 0, 0, 0, 0));
        assert_eq!(clock.next(), at(start, 25_000));
    }

    fn live_sample(secs: u64, pushed: u64, chunks: u64, bytes_out: u64, skips: u64) -> LiveSample {
        LiveSample {
            elapsed: Duration::from_secs(secs),
            recorder: record::pipeline::RecordStats {
                video: record::feeder::Counts {
                    pushed,
                    repeated: 0,
                    dropped: 0,
                },
                queue: 1,
                size: 0,
            },
            tapdrop: 0,
            ratios: vec![Some(0.999_987)],
            server: ::live::server::ServerStats {
                chunks,
                bytes_out,
                viewers: 2,
                skips,
            },
        }
    }

    #[test]
    fn live_line_format() {
        let start = Instant::now();
        let mut clock = LiveClock::new(start);
        assert!(!clock.due(at(start, 4999)));
        assert!(clock.due(at(start, 5000)));
        let mut plan = record_plan(&["HDMI (ezcap Live GAMER ULTRA)"]);
        plan.kbps = 6000;
        // 7.75 MB in 5 s: 12.4 Mbps.
        let line = clock.line(at(start, 5000), &plan, &live_sample(300, 300, 50, 7_750_000, 0));
        assert_eq!(
            line,
            "[live] t=00:05:00 src=device enc=nvh264enc 1920x1080@60 kbps=6000 pushed=300 repeated=0 \
             tapdrop=0 queue=1 chunks=50 out=12.4Mbps viewers=2 skips=0 \
             audio=mix,\"HDMI (ezcap Live GAMER ULTRA)\":0.999987"
        );
        assert_eq!(clock.next(), at(start, 10_000));
    }

    #[test]
    fn live_line_counts_the_period() {
        let start = Instant::now();
        let mut clock = LiveClock::new(start);
        let plan = record_plan(&[]);
        clock.line(at(start, 5000), &plan, &live_sample(5, 300, 50, 5_000_000, 1));
        let line = clock.line(at(start, 10_000), &plan, &live_sample(10, 600, 99, 7_500_000, 4));
        assert!(
            line.contains(" pushed=300 repeated=0 tapdrop=0 queue=1 chunks=49 out=4.0Mbps viewers=2 skips=3 audio=-"),
            "{line}"
        );
    }

    #[test]
    fn without_stats_only_the_summary_is_kept() {
        let start = Instant::now();
        let mut stats = Stats::new(start, false);
        // Idle: no report is wanted.
        assert_eq!(stats.next_report(), None);
        stats.received(2);
        stats.presented(at(start, 2), at(start, 8), at(start, 10));
        stats.presented(at(start, 20), at(start, 22), at(start, 24));
        assert_eq!(stats.next_report(), Some(at(start, 1000)));
        // Nothing recorded for the line.
        assert!(stats.ready_ms.is_empty() && stats.last_present.is_none());
        let report = stats.report(at(start, 1000)).unwrap();
        assert_eq!(report.line, None);
        assert_eq!(
            report.summary,
            Summary {
                presented: 2,
                latency_ms: Some(6.0)
            }
        );
        // One more report tells the frames stopped, then none is wanted.
        assert_eq!(stats.next_report(), Some(at(start, 2000)));
        assert_eq!(stats.report(at(start, 2000)).unwrap().summary, Summary::EMPTY);
        assert_eq!(stats.next_report(), None);
    }
}
