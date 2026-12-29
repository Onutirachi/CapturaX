//! The Quality category both panels show (recording FR-023 to FR-026, direct link FR-010): the
//! source the panel would take, its Resolution and FPS items, the Bitrate with its **Automatic**
//! switch, and each panel's own rows (the Record panel's device Mode, Color range, Codec and its
//! estimate; the Stream panel's "≈ X Mbps/viewer"). Each panel builds its rows
//! (`recording::logic::panel::quality_rows`, `live::logic::panel::quality_rows`); the types are one.

use record::encoders::{Codec, Encoder};

use crate::features::preview::logic::Item;
use crate::features::recording::logic::ShownName;

/// The video source the Quality category shows: what the panel would take now.
#[derive(Debug, Clone, PartialEq)]
pub enum QualitySource {
    /// A device: its id and name, the **Preview** tag (the preview's device), and the mode its
    /// first items give (the Record panel: the mode it records in, none when its choice does not
    /// resolve; the Stream panel: the preview's mode, a session's or the largest).
    Device {
        id: String,
        name: String,
        preview: bool,
        mode: Option<capture::Mode>,
    },
    /// A screen, a window or the portal's source: its shown name and native size and rate (0
    /// when not known yet: a portal source before it plays, a window on a screen not listed).
    Screen {
        name: ShownName,
        width: u32,
        height: u32,
        fps: u32,
    },
    /// Nothing to take (no device listed, the chosen device or window gone).
    None,
}

impl QualitySource {
    /// The source's rate as the toolbar writes it (`60`, `59.94`): a device's mode's, a screen's
    /// whole rate; empty without one.
    pub fn rate_text(&self) -> String {
        match self {
            QualitySource::Device { mode: Some(mode), .. } => capture::mode::rate_text(mode.fps),
            QualitySource::Screen { fps, .. } => fps.to_string(),
            QualitySource::Device { mode: None, .. } | QualitySource::None => String::new(),
        }
    }
}

/// A video made smaller than chosen, as its encoder or a live's viewers cannot take the size
/// (compatibility FR-002, FR-002a): what the panel warns of, the notice tells and the plan makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reduced {
    /// The size made.
    pub size: (u32, u32),
    pub codec: Codec,
}

impl Reduced {
    /// What `encoder` makes of `size`; none when it takes it as it is.
    pub fn of(size: (u32, u32), encoder: &Encoder, live: bool) -> Option<Self> {
        let fitted = record::fit::fit(size, encoder.limit, live);
        (fitted != size).then_some(Self {
            size: fitted,
            codec: encoder.codec,
        })
    }

    /// The final size and the format, as the warning and the notice write them.
    pub fn texts(&self) -> (String, &'static str) {
        (format!("{} × {}", self.size.0, self.size.1), codec_name(self.codec))
    }
}

/// The frames a second a capped capture gives at most (compatibility FR-005a): more than it chosen
/// is warned of.
pub const CAPPED_FPS: u32 = 60;

/// A format as Codec names it (recording FR-025).
pub fn codec_name(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "H.264",
        Codec::Hevc => "HEVC",
        Codec::Av1 => "AV1",
    }
}

/// The Quality category's rows: the source, Resolution's and FPS's items (None the source's own)
/// with the chosen ones, the Bitrate, and the panel's own rows.
#[derive(Debug, Clone, PartialEq)]
pub struct QualityRows {
    pub source: QualitySource,
    pub resolutions: Vec<Option<u32>>,
    pub resolution: usize,
    pub rates: Vec<Option<u32>>,
    pub rate: usize,
    /// Bitrate's **Automatic** switch and the value in effect, in kbit/s (the automatic one while
    /// on).
    pub auto: bool,
    pub kbps: u32,
    /// The warning: the size made when the choices need a smaller one.
    pub reduced: Option<Reduced>,
    /// The warning under FPS: more is chosen than the capture gives ([`CAPPED_FPS`]).
    pub capped: bool,
    pub panel: PanelRows,
}

impl QualityRows {
    /// The rows of a source whose capture is `capped`: warned of when a screen's or window's chosen
    /// rate is above what it gives.
    pub fn with_cap(mut self, capped: bool) -> Self {
        let chosen = self.rates.get(self.rate).copied().flatten();
        self.capped = capped
            && match self.source {
                QualitySource::Screen { fps, .. } => chosen.unwrap_or(fps) > CAPPED_FPS,
                QualitySource::Device { .. } | QualitySource::None => false,
            };
        self
    }
}

/// The rows only one panel has.
#[derive(Debug, Clone, PartialEq)]
pub enum PanelRows {
    Record {
        /// A device's Mode items as the toolbar's (the choice it records in marked) and its color
        /// choices; empty and Auto for another source. The preview's device shows the
        /// preview's choices, locked (FR-024).
        modes: Vec<Item>,
        color: capture::ColorChoice,
        /// The live holds the device: its color standard is locked, as a change would reach the live
        /// (compatibility FR-013).
        streamed: bool,
        /// Codec's items, one per format the encoder table holds (FR-025), and the chosen one.
        codecs: Vec<record::encoders::Encoder>,
        codec: usize,
        /// "≈ X GB per hour" for the video and the audio tracks (FR-026).
        gb_per_hour: f64,
    },
    Stream {
        /// "≈ X Mbps/viewer": the video plus the audio track (direct link FR-010).
        per_viewer: f64,
    },
}

/// What either panel's Quality category asks (indexes into the rows last shown). Mode, Color
/// range, Color standard and Codec are the Record panel's only.
#[derive(Debug, Clone)]
pub enum QualityUi {
    Mode(usize),
    Range(usize),
    /// The device's color standard: 0 Auto, 1 BT.601, 2 BT.709.
    Standard(usize),
    /// An item of Resolution: 0 the source's, then the heights below it.
    Resolution(usize),
    /// An item of FPS: 0 the source's, then the rates below it.
    Fps(usize),
    Codec(usize),
    Auto(bool),
    /// The Mbps field's text.
    Mbps(String),
}

/// The manual bitrate typed in the field, in Mbit/s: a whole number kept within `range`
/// ([`settings::RECORD_BITRATE_MBPS`], recording FR-026, or [`settings::LIVE_BITRATE_MBPS`]);
/// none when it is not a number.
pub fn typed_mbps(text: &str, range: std::ops::RangeInclusive<u32>) -> Option<u32> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some((value.round().max(0.0) as u32).clamp(*range.start(), *range.end()))
}

/// A bitrate in Mbit/s as the field shows it: "12", "8.5".
pub fn mbps_text(kbps: u32) -> String {
    if kbps.is_multiple_of(1000) {
        (kbps / 1000).to_string()
    } else {
        format!("{:.1}", f64::from(kbps) / 1000.0)
    }
}
