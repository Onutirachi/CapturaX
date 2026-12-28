//! Encoder table, validation and order (research R4, data-model.md "Encoder table").

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use capture::set_option;
use gst::prelude::*;

/// A video format the recording offers (FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
}

impl Codec {
    /// Every format, in the Codec list's order.
    pub const ALL: [Codec; 3] = [Self::H264, Self::Hevc, Self::Av1];
}

/// Who makes the encoder: the tag beside each format (FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Software,
}

impl Vendor {
    /// The vendor of a PCI vendor id (DXGI's `VendorId`, sysfs' `vendor`).
    pub fn from_pci_id(id: u32) -> Option<Vendor> {
        match id {
            0x10de => Some(Self::Nvidia),
            0x1002 | 0x1022 => Some(Self::Amd),
            0x8086 => Some(Self::Intel),
            _ => None,
        }
    }
}

/// One working encoder in the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoder {
    pub codec: Codec,
    /// The GStreamer element's factory name.
    pub element: String,
    pub vendor: Vendor,
    /// The graphics card it works on; none for software or when it does not say.
    pub card: Option<Card>,
    /// The largest width and height it takes.
    pub limit: (u32, u32),
    /// One of Intel's low-power encoders: after the normal one of the same maker.
    pub low_power: bool,
}

/// A graphics card, as an encoder names its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Card {
    /// Windows' identifier of the adapter.
    Luid(i64),
    /// Linux's render node (`/dev/dri/renderD128`).
    Node(String),
}

impl std::fmt::Display for Card {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Luid(luid) => write!(f, "card {luid:#x}"),
            Self::Node(node) => write!(f, "card {node}"),
        }
    }
}

impl Encoder {
    /// An encoder that did not say its card, with its maker's limit.
    pub fn new(codec: Codec, element: impl Into<String>, vendor: Vendor) -> Self {
        let element = element.into();
        let name = Name::parse(&element);
        Self {
            codec,
            limit: ceiling(codec, vendor, name.map(|n| n.family)),
            low_power: name.is_some_and(|n| n.low_power),
            card: None,
            element,
            vendor,
        }
    }
}

/// The elements an encoder may come from, in the order of preference within a maker (research R4's
/// Windows and Linux columns in one list; each system registers only its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    Nv,
    Amf,
    Va,
    Qsv,
    D3d12,
    X264,
    OpenH264,
}

/// What an element's name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Name {
    family: Family,
    codec: Codec,
    low_power: bool,
    /// The number of a card after the first; 0 for the first.
    device: u32,
}

impl Name {
    /// The name of an encoder the app uses, the second card's and the low-power ones included
    /// (compatibility research R3): `nvh264enc`, `amfh265device1enc`, `vah264lpenc`,
    /// `varenderD129av1enc`. None for any other, such as NVENC's Direct3D 11 and automatic modes.
    fn parse(element: &str) -> Option<Name> {
        let software = |family| Name {
            family,
            codec: Codec::H264,
            low_power: false,
            device: 0,
        };
        match element {
            "x264enc" => return Some(software(Family::X264)),
            "openh264enc" => return Some(software(Family::OpenH264)),
            _ => {}
        }
        let name = element.strip_suffix("enc")?;
        let (family, mut rest) = [
            ("nv", Family::Nv),
            ("amf", Family::Amf),
            ("va", Family::Va),
            ("qsv", Family::Qsv),
            ("d3d12", Family::D3d12),
        ]
        .into_iter()
        .find_map(|(prefix, family)| Some((family, name.strip_prefix(prefix)?)))?;
        let mut device = 0;
        // VA's card comes before the format: the render node on Linux, a number on Windows.
        if let Some(numbered) = rest.strip_prefix("renderD").or_else(|| rest.strip_prefix("device")) {
            let digits = numbered.bytes().take_while(u8::is_ascii_digit).count();
            if family != Family::Va || digits == 0 {
                return None;
            }
            // "129av1" and "1h264": no format begins with a digit.
            device = numbered[..digits].parse().ok()?;
            rest = &numbered[digits..];
        }
        let (codec, rest) = [("h264", Codec::H264), ("h265", Codec::Hevc), ("av1", Codec::Av1)]
            .into_iter()
            .find_map(|(prefix, codec)| Some((codec, rest.strip_prefix(prefix)?)))?;
        let low_power = family == Family::Va && rest == "lp";
        if !rest.is_empty() && !low_power {
            if family == Family::Va {
                return None;
            }
            device = rest.strip_prefix("device")?.parse().ok()?;
        }
        // Only its H.264 encoder was tried.
        if family == Family::D3d12 && codec != Codec::H264 {
            return None;
        }
        Some(Name {
            family,
            codec,
            low_power,
            device,
        })
    }

    /// The vendor the name tells; none for `va*` and `d3d12*`, which take the vendor of the
    /// adapter they open (see [`adapter_vendor`]).
    fn vendor(self) -> Option<Vendor> {
        match self.family {
            Family::Nv => Some(Vendor::Nvidia),
            Family::Amf => Some(Vendor::Amd),
            Family::Qsv => Some(Vendor::Intel),
            Family::X264 | Family::OpenH264 => Some(Vendor::Software),
            Family::Va | Family::D3d12 => None,
        }
    }
}

/// An element's family; none for a name [`Name::parse`] does not know.
fn family(encoder: &gst::Element) -> Option<Family> {
    Some(Name::parse(&encoder.factory()?.name())?.family)
}

/// The largest size a maker's encoders take per format (compatibility research R2), over whatever
/// an element says: Media Foundation says 8192 for all, VA nothing when its driver does not tell,
/// and QSV its longest side for both.
fn ceiling(codec: Codec, vendor: Vendor, family: Option<Family>) -> (u32, u32) {
    match (vendor, codec) {
        (Vendor::Software, _) if family == Some(Family::OpenH264) => (3840, 2160),
        (Vendor::Software, _) => (16384, 16384),
        (_, Codec::H264) => (4096, 4096),
        (Vendor::Amd, _) => (8192, 4352),
        _ => (8192, 8192),
    }
}

/// The largest width and height of an element's sink caps, held under `ceiling`.
fn limit(caps: &gst::CapsRef, ceiling: (u32, u32)) -> (u32, u32) {
    let largest = |field: &str, ceiling: u32| {
        caps.iter()
            .filter_map(|structure| largest_value(structure.value(field).ok()?))
            .max()
            .map_or(ceiling, |most| most.min(ceiling))
    };
    (largest("width", ceiling.0), largest("height", ceiling.1))
}

/// The largest number of a caps field: a number, a range or a list of them.
fn largest_value(value: &gst::glib::SendValue) -> Option<u32> {
    if let Ok(range) = value.get::<gst::IntRange<i32>>() {
        return u32::try_from(range.max()).ok();
    }
    if let Ok(list) = value.get::<gst::List>() {
        return list.iter().filter_map(largest_value).max();
    }
    u32::try_from(value.get::<i32>().ok()?).ok()
}

/// The caps an element's sink takes.
fn sink_caps(factory: &gst::ElementFactory) -> Option<gst::Caps> {
    factory
        .static_pad_templates()
        .iter()
        .find(|t| t.direction() == gst::PadDirection::Sink)
        .map(|t| t.caps())
}

/// Tells the PCI vendor id of a render node's card (`platform::card_vendor`).
pub type NodeVendor = fn(&Path) -> Option<u32>;

/// The card an element says it works on.
fn card(element: &gst::Element) -> Option<Card> {
    if let Some(property) = element.find_property("adapter-luid")
        && property.value_type() == i64::static_type()
    {
        return Some(element.property::<i64>("adapter-luid"))
            .filter(|luid| *luid != 0)
            .map(Card::Luid);
    }
    element.find_property("device-path")?;
    let node = element.property::<Option<String>>("device-path")?;
    // Not a node on Windows, where VA gives its adapter's number here.
    node.starts_with('/').then_some(Card::Node(node))
}

/// Gives an encoder that does not say its card (NVENC) the first of its maker's in `cards`, each a
/// PCI vendor id and Windows' identifier, in the system's order (compatibility FR-004).
pub fn tell_cards(encoders: &mut [Encoder], cards: &[(u32, i64)]) {
    for encoder in encoders.iter_mut().filter(|encoder| encoder.card.is_none()) {
        encoder.card = cards
            .iter()
            .find(|(vendor, _)| Vendor::from_pci_id(*vendor) == Some(encoder.vendor))
            .map(|(_, luid)| Card::Luid(*luid));
    }
}

/// The vendor of the adapter a `d3d12*` or `va*` element opened: `d3d12*` says its DXGI
/// `vendor-id`; a `va*` one its render node, whose card tells it. Else its long name is searched
/// for the driver's vendor, and last it is taken to be the presenting GPU's.
fn adapter_vendor(
    element: &gst::Element,
    card: Option<&Card>,
    preferred: Option<Vendor>,
    node_vendor: NodeVendor,
) -> Option<Vendor> {
    if element.find_property("vendor-id").is_some() {
        return Vendor::from_pci_id(element.property::<u32>("vendor-id"));
    }
    if let Some(Card::Node(node)) = card
        && let Some(vendor) = node_vendor(Path::new(node)).and_then(Vendor::from_pci_id)
    {
        return Some(vendor);
    }
    let name = element
        .factory()
        .and_then(|f| f.metadata(gst::ELEMENT_METADATA_LONGNAME).map(str::to_lowercase))
        .unwrap_or_default();
    if name.contains("intel") {
        Some(Vendor::Intel)
    } else if name.contains("amd") || name.contains("radeon") {
        Some(Vendor::Amd)
    } else if name.contains("nvidia") {
        Some(Vendor::Nvidia)
    } else {
        preferred.filter(|v| *v != Vendor::Software).or(Some(Vendor::Intel))
    }
}

/// Where a hardware vendor ranks: the presenting GPU's first, then NVIDIA, AMD, Intel.
fn rank(vendor: Vendor, preferred: Option<Vendor>) -> usize {
    if Some(vendor) == preferred {
        return 0;
    }
    match vendor {
        Vendor::Nvidia => 1,
        Vendor::Amd => 2,
        Vendor::Intel => 3,
        Vendor::Software => 4,
    }
}

/// The table from the validated encoders (research R4): one per format, the best hardware one by
/// vendor (`preferred`, the presenting GPU's, first, then NVIDIA, AMD, Intel; within a vendor
/// the normal ones before the low-power, by [`Family`], then the first card); Software only for H.264 when no hardware H.264 works. In [`Codec::ALL`]'s
/// order.
pub fn order(validated: &[Encoder], preferred: Option<Vendor>) -> Vec<Encoder> {
    let preferred = preferred.filter(|v| *v != Vendor::Software);
    Codec::ALL
        .into_iter()
        .filter_map(|codec| {
            let position = |e: &Encoder| {
                let name = Name::parse(&e.element);
                (e.low_power, name.is_none(), name.map(|n| (n.family, n.device)))
            };
            let hardware = validated
                .iter()
                .filter(|e| e.codec == codec && e.vendor != Vendor::Software)
                .min_by_key(|e| (rank(e.vendor, preferred), position(e)));
            let software = || {
                validated
                    .iter()
                    .filter(|e| codec == Codec::H264 && e.codec == codec && e.vendor == Vendor::Software)
                    .min_by_key(|e| position(e))
            };
            hardware.or_else(software).cloned()
        })
        .collect()
}

/// An encoder that failed at Start leaves the validated list for the rest of the run (research
/// R4); [`order`] on what is left puts the next one in its place.
pub fn mark_failed(validated: &mut Vec<Encoder>, element: &str) {
    validated.retain(|e| e.element != element);
}

/// Whether an encoder's failure will come again (reliability FR-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Failure {
    /// The computer cannot run it: left out for the rest of the run.
    Repeats,
    /// It may work the next time (its sessions in use, the driver busy).
    Passing,
}

/// The texts of a failure that repeats (reliability research R6): NVIDIA's status names, and
/// GStreamer's for a format NVENC refused. `INVALID_PARAM` is not here: it also comes for a size
/// the encoder does not take, and from a session being closed.
const REPEATING: &[&str] = &[
    "NV_ENC_ERR_NO_ENCODE_DEVICE",
    "NV_ENC_ERR_UNSUPPORTED_DEVICE",
    "NV_ENC_ERR_INVALID_VERSION",
    "NV_ENC_ERR_UNSUPPORTED_PARAM",
    "NV_ENC_ERR_UNIMPLEMENTED",
    "Failed to set format",
];

/// Whether an error posted by an encoder repeats. A text not known counts as passing: that costs
/// one more failed try, the opposite mistake costs the encoder until the app restarts.
pub fn failure(error: &gst::glib::Error, debug: &str) -> Failure {
    let refused = error.kind::<gst::CoreError>() == Some(gst::CoreError::Negotiation);
    if refused || REPEATING.iter().any(|text| debug.contains(text)) {
        Failure::Repeats
    } else {
        Failure::Passing
    }
}

/// Set to `software`, `nvidia`, `amd` or `intel` to keep only that maker's encoders (SC-010).
pub const ENCODER_VARIABLE: &str = "CAPTURAX_ENCODER";

/// The maker [`ENCODER_VARIABLE`] keeps; none keeps all.
fn only(value: &str) -> Option<Vendor> {
    match value.to_ascii_lowercase().as_str() {
        "software" => Some(Vendor::Software),
        "nvidia" => Some(Vendor::Nvidia),
        "amd" => Some(Vendor::Amd),
        "intel" => Some(Vendor::Intel),
        _ => None,
    }
}

/// Frames each candidate encodes in its check.
const CHECK_FRAMES: u32 = 10;
/// A candidate not open within this is left out (reliability FR-015): a safety limit against a
/// stuck driver, as OBS's encoder tests have (10 s for Intel's).
const OPEN_LIMIT: Duration = Duration::from_secs(10);
/// A candidate that gives no key frame within this, once open, is left out.
const CHECK_LIMIT: Duration = Duration::from_secs(1);

/// Validates the encoders on a worker thread (research R4): each registered candidate encodes
/// [`CHECK_FRAMES`] frames of 1280 × 720 test video and is kept when it opens within
/// [`OPEN_LIMIT`] and a key frame comes out within [`CHECK_LIMIT`] of that. `preferred` is the
/// presenting GPU's vendor and `node_vendor` tells the one of a Linux card. [`ENCODER_VARIABLE`]
/// keeps one maker's. Calls `on_ready` once with the validated encoders; [`order`] makes the table from them.
pub fn probe_encoders(
    preferred: Option<Vendor>,
    node_vendor: NodeVendor,
    on_ready: impl FnOnce(Vec<Encoder>) + Send + 'static,
) {
    let only = std::env::var(ENCODER_VARIABLE).ok().and_then(|value| only(&value));
    let spawned = std::thread::Builder::new().name("encoder-probe".into()).spawn(move || {
        let started = Instant::now();
        let validated = validate_all(preferred, node_vendor, only);
        log::info!(
            "encoders: {} in {} ms (preferred {preferred:?}{})",
            order(&validated, preferred)
                .iter()
                .map(|e| format!("{:?} {} {:?}", e.codec, e.element, e.vendor))
                .collect::<Vec<_>>()
                .join(", "),
            started.elapsed().as_millis(),
            only.map(|v| format!(", {v:?} only")).unwrap_or_default(),
        );
        on_ready(validated);
    });
    if let Err(e) = spawned {
        log::error!("encoders: no probe thread: {e}");
    }
}

/// The registered encoders the app uses, in the formats' order: by type and name, whatever their
/// rank, since every VA encoder has none (compatibility research R3).
fn candidates() -> Vec<(Name, gst::ElementFactory)> {
    let kind = gst::ElementFactoryType::ENCODER | gst::ElementFactoryType::MEDIA_VIDEO;
    let mut found: Vec<_> = gst::ElementFactory::factories_with_type(kind, gst::Rank::NONE)
        .into_iter()
        .filter_map(|factory| Some((Name::parse(&factory.name())?, factory)))
        .collect();
    found.sort_by_key(|(name, _)| {
        let codec = Codec::ALL.iter().position(|c| *c == name.codec);
        (codec, name.family, name.low_power, name.device)
    });
    found
}

/// Every registered candidate that passes its check, of the maker `only` when it is given.
fn validate_all(preferred: Option<Vendor>, node_vendor: NodeVendor, only: Option<Vendor>) -> Vec<Encoder> {
    if let Err(e) = gst::init() {
        log::error!("encoders: GStreamer: {e}");
        return Vec::new();
    }
    load_media_foundation();
    let mut validated = Vec::new();
    for (name, factory) in candidates() {
        let element = factory.name();
        let other = |vendor: Option<Vendor>| only.is_some() && vendor.is_some() && vendor != only;
        if other(name.vendor()) {
            continue;
        }
        let (card, result) = check(&element, preferred, node_vendor, OPEN_LIMIT);
        let shown = card.as_ref().map_or("card not told".to_string(), Card::to_string);
        let result = result.and_then(|vendor| match other(Some(vendor)) {
            true => Err(format!("{vendor:?}, not asked for")),
            false => Ok(vendor),
        });
        let vendor = result.as_ref().ok().copied().or(name.vendor());
        // A maker not known yet has the format's largest ceiling.
        let ceiling = ceiling(name.codec, vendor.unwrap_or(Vendor::Intel), Some(name.family));
        let limit = sink_caps(&factory).map_or(ceiling, |caps| limit(&caps, ceiling));
        let (width, height) = limit;
        match result {
            Ok(vendor) => {
                log::info!("encoders: {element} kept: {vendor:?}, {shown}, up to {width}x{height}");
                validated.push(Encoder {
                    card,
                    limit,
                    ..Encoder::new(name.codec, element, vendor)
                });
            }
            Err(reason) => log::info!("encoders: {element} left out: {reason}; {shown}, up to {width}x{height}"),
        }
    }
    validated
}

/// Loads GStreamer's Media Foundation plugin before NVENC is first used (research R4 "Media
/// Foundation first"): the plugin activates NVIDIA's encoder MFTs as it loads, and once NVENC
/// has run in the process, every later NVENC session is refused. Loaded first, both work. Does
/// nothing where the plugin is missing (every system but Windows).
fn load_media_foundation() {
    let started = Instant::now();
    match gst::Registry::get().find_plugin("mediafoundation").map(|p| p.load()) {
        Some(Ok(_)) => log::info!(
            "encoders: Media Foundation loaded first in {} ms",
            started.elapsed().as_millis()
        ),
        Some(Err(e)) => log::warn!("encoders: Media Foundation not loaded: {e}"),
        None => {}
    }
}

/// How far a check is.
enum Progress {
    /// The element exists, on this card.
    Made(Option<Card>),
    /// The encoder took the format: the first frame reached it.
    Open,
    /// The vendor when a key frame came out.
    Ended(Result<Vendor, String>),
    Closed,
}

/// Encodes test frames with `element`; its card, and its vendor when it opens within `open_limit` and a key
/// frame comes out within [`CHECK_LIMIT`] of that. The encoder runs on a thread of its own, since
/// a stuck driver returns neither from opening nor from closing: that thread is then abandoned.
fn check(
    element: &str,
    preferred: Option<Vendor>,
    node_vendor: NodeVendor,
    open_limit: Duration,
) -> (Option<Card>, Result<Vendor, String>) {
    let (sender, progress) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let name = element.to_owned();
    let spawned = std::thread::Builder::new().name("encoder-check".into()).spawn(move || {
        encode_test(&name, preferred, node_vendor, &sender, &stopped);
        let _ = sender.send(Progress::Closed);
    });
    if let Err(e) = spawned {
        return (None, Err(e.to_string()));
    }

    let mut card = None;
    let mut next = progress.recv_timeout(open_limit);
    if let Ok(Progress::Made(told)) = next {
        card = told;
        next = progress.recv_timeout(open_limit);
    }
    if let Err(mpsc::RecvTimeoutError::Timeout) = next {
        stop.store(true, Ordering::Relaxed);
        return (card, Err(format!("not open within {} ms", open_limit.as_millis())));
    }
    if let Ok(Progress::Open) = next {
        next = progress.recv_timeout(CHECK_LIMIT);
    }
    let result = match next {
        Ok(Progress::Ended(result)) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            Err(format!("no key frame within {} ms of opening", CHECK_LIMIT.as_millis()))
        }
        _ => Err("the check ended with no result".to_string()),
    };
    stop.store(true, Ordering::Relaxed);
    // The next check starts with this session closed.
    let closing = Instant::now();
    loop {
        match progress.recv_timeout(open_limit.saturating_sub(closing.elapsed())) {
            Ok(Progress::Closed) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {
                log::warn!("encoders: {element} does not close after its check");
                break;
            }
        }
    }
    (card, result)
}

/// The part of [`check`] on the encoder's thread: tells `progress` when the encoder is open and
/// how the encoding ended, then closes it. `stop` ends it early.
fn encode_test(
    element: &str,
    preferred: Option<Vendor>,
    node_vendor: NodeVendor,
    progress: &mpsc::Sender<Progress>,
    stop: &AtomicBool,
) {
    let pipeline = gst::Pipeline::new();
    let result = encode_key_frame(&pipeline, element, preferred, node_vendor, progress, stop);
    let _ = progress.send(Progress::Ended(result));
    let _ = pipeline.set_state(gst::State::Null);
}

fn encode_key_frame(
    pipeline: &gst::Pipeline,
    element: &str,
    preferred: Option<Vendor>,
    node_vendor: NodeVendor,
    progress: &mpsc::Sender<Progress>,
    stop: &AtomicBool,
) -> Result<Vendor, String> {
    let source = gst::ElementFactory::make("videotestsrc")
        .property("num-buffers", CHECK_FRAMES as i32)
        .build()
        .map_err(|e| e.to_string())?;
    let caps = gst::Caps::builder("video/x-raw")
        .field("format", "NV12")
        .field("width", 1280i32)
        .field("height", 720i32)
        .field("framerate", gst::Fraction::new(30, 1))
        .build();
    let filter = gst::ElementFactory::make("capsfilter")
        .property("caps", &caps)
        .build()
        .map_err(|e| e.to_string())?;
    // Passes NV12 through to the hardware encoders; `openh264enc` takes only I420.
    let convert = gst::ElementFactory::make("videoconvert")
        .build()
        .map_err(|e| e.to_string())?;
    let encoder = gst::ElementFactory::make(element).build().map_err(|e| e.to_string())?;
    let card = card(&encoder);
    let _ = progress.send(Progress::Made(card.clone()));
    if family(&encoder) == Some(Family::Va) && bitrate_mode(&encoder).is_none() {
        return Err("it keeps no bitrate: neither VBR nor CBR".to_string());
    }
    configure(&encoder, 4000, 30);
    let sink = gst_app::AppSink::builder().sync(false).build();
    let profile = high_profile(&encoder).map_err(|e| e.to_string())?;
    let mut chain = vec![&source, &filter, &convert, &encoder];
    chain.extend(&profile);
    chain.push(sink.upcast_ref::<gst::Element>());
    pipeline.add_many(&chain).map_err(|e| e.to_string())?;
    gst::Element::link_many(chain).map_err(|e| e.to_string())?;

    // The session opens as the encoder takes the format, which comes before the first frame.
    let opened = progress.clone();
    encoder
        .static_pad("sink")
        .ok_or("no sink pad")?
        .add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            let _ = opened.send(Progress::Open);
            gst::PadProbeReturn::Remove
        });
    let (sender, key_frame) = mpsc::channel();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let key = sample
                    .buffer()
                    .is_some_and(|b| !b.flags().contains(gst::BufferFlags::DELTA_UNIT));
                if key {
                    let _ = sender.send(());
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    pipeline.set_state(gst::State::Playing).map_err(|e| e.to_string())?;
    let bus = pipeline.bus().ok_or("no bus")?;
    while key_frame.try_recv().is_err() {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".to_string());
        }
        if let Some(message) = bus.timed_pop_filtered(
            gst::ClockTime::from_mseconds(10),
            &[gst::MessageType::Error, gst::MessageType::Eos],
        ) {
            if let gst::MessageView::Error(e) = message.view() {
                return Err(e.error().to_string());
            }
            // EOS: every frame came out; the key frame was sent before it.
            key_frame.try_recv().map_err(|_| "no key frame".to_string())?;
            break;
        }
    }
    let vendor = Name::parse(element)
        .and_then(Name::vendor)
        .or_else(|| adapter_vendor(&encoder, card.as_ref(), preferred, node_vendor))
        .ok_or_else(|| "unknown vendor".to_string())?;
    if holds_no_bitrate(family(&encoder), vendor) {
        return Err("it passes 3 times its bitrate in every mode".to_string());
    }
    Ok(vendor)
}

/// Variable bitrate with `bitrate_kbps` as the target and a 1.5× maximum, a key frame every `fps`
/// frames (1 s), no B-frames, and each encoder's preset (research R4 "Common settings").
/// NVENC also spends its bits where the eye sees them: spatial and temporal adaptive
/// quantization, as OBS's default tuning (hardening FR-016, research R14; at 2160p60 still far
/// above real time, the size within 4% of the target).
pub fn configure(encoder: &gst::Element, bitrate_kbps: u32, fps: u32) {
    let maximum = bitrate_kbps.max(1).saturating_mul(3) / 2;
    configure_with_gop(encoder, bitrate_kbps, maximum, fps.max(1));
    if family(encoder) == Some(Family::Nv) {
        set_option(encoder, "spatial-aq", "true");
        set_option(encoder, "temporal-aq", "true");
    }
}

/// Asks an H.264 encoder that can for the High profile, as OBS and Sunshine do; it goes right after the encoder.
/// Asked for nothing, `nvh264enc` takes the first profile by name, Constrained Baseline, and `amfh264enc`
/// Main (compatibility research R13, REC-1). `openh264enc` only writes the name in the stream: left as it is.
pub(crate) fn high_profile(encoder: &gst::Element) -> Result<Option<gst::Element>, gst::glib::BoolError> {
    let high = gst::Caps::builder("video/x-h264").field("profile", "high").build();
    let can = encoder
        .static_pad("src")
        .is_some_and(|pad| pad.pad_template_caps().can_intersect(&high));
    if !can || family(encoder) == Some(Family::OpenH264) {
        return Ok(None);
    }
    gst::ElementFactory::make("capsfilter")
        .property("caps", &high)
        .build()
        .map(Some)
}

/// Each live encoder's low-delay switch (live research R3), set over [`configure`]'s settings.
/// VA's `b-frames=0` is already among them; `openh264enc` has none.
fn live_switches(family: Family) -> &'static [(&'static str, &'static str)] {
    match family {
        Family::Nv => &[("zerolatency", "true"), ("rc-lookahead", "0")],
        // The usage is required, not a preference: without it the iGPU does not keep 1080p60 in
        // real time. The rate control holds the peaks (compatibility research R5).
        Family::Amf => &[("usage", "ultra-low-latency"), ("rate-control", "lcvbr")],
        Family::Va => &[("b-frames", "0")],
        Family::Qsv => &[("low-latency", "true")],
        Family::X264 => &[("tune", "zerolatency")],
        // Its VBR has no buffer to set and passes twice the target (compatibility research R5).
        Family::D3d12 => &[("rate-control", "cbr")],
        Family::OpenH264 => &[],
    }
}

/// [`configure`] for a live (live research R3): the same rate control and no B-frames, a GOP of
/// 2 s, and each encoder's low-delay switch. The key frame every second comes from `isofmp4mux`,
/// which asks for one at each fragment start; the encoder's own GOP is only a fallback, at 2 s
/// so it never lands one frame before a request (x264 on Linux did with 1 s, probe P2b).
pub fn configure_live(encoder: &gst::Element, bitrate_kbps: u32, fps: u32) {
    let maximum = live_maximum_kbps(bitrate_kbps);
    configure_with_gop(encoder, bitrate_kbps, maximum, fps.max(1).saturating_mul(2));
    let Some(family) = family(encoder) else {
        return;
    };
    for (property, value) in live_switches(family) {
        set_option(encoder, property, value);
    }
    // A bounded frame size (live research R3, T087): a VBV of an eighth of a second of the
    // maximum rate, so a key frame does not hold a chunk back on an upload at the live's rate.
    let vbv = live_vbv_kbits(bitrate_kbps);
    match family {
        Family::Nv => set_option(encoder, "vbv-buffer-size", &vbv.to_string()),
        Family::X264 => set_option(
            encoder,
            "option-string",
            &format!("vbv-maxrate={maximum}:vbv-bufsize={vbv}"),
        ),
        // The least VA takes is half a second of the maximum: under it, it uses 2 s. With that
        // much, only the target as the maximum keeps 1 s within 1.5 times.
        Family::Va => {
            set_option(encoder, "target-percentage", "100");
            set_option(encoder, "cpb-size", &bitrate_kbps.max(1).div_ceil(2).to_string());
        }
        // It has no buffer to set, and Intel's runtime then takes 2 s of the maximum: each frame is bounded
        // instead (compatibility research R5; not tried on Intel hardware).
        Family::Qsv => {
            let (key, other) = live_frame_bytes(bitrate_kbps, fps);
            set_option(encoder, "max-frame-size-i", &key.to_string());
            set_option(encoder, "max-frame-size-p", &other.to_string());
        }
        _ => {}
    }
}

/// The live's maximum rate: 1 s holds it and the VBV's eighth of a second, together 1.5 times the
/// target (FR-007).
fn live_maximum_kbps(bitrate_kbps: u32) -> u32 {
    (bitrate_kbps.max(1).saturating_mul(4) / 3).max(1)
}

/// The most bytes of a key frame and of another one, for 1 s with its one key frame to hold at most 1.5 times
/// the bitrate (FR-007): a quarter of a second of it, and 1.25 times an even share.
fn live_frame_bytes(bitrate_kbps: u32, fps: u32) -> (u32, u32) {
    let second = u64::from(bitrate_kbps.max(1)) * 1000 / 8;
    let bytes = |bytes: u64| u32::try_from(bytes.max(1)).unwrap_or(u32::MAX);
    (bytes(second / 4), bytes(second * 5 / 4 / u64::from(fps.max(1))))
}

/// The live's VBV in kbits: an eighth of a second of the maximum rate.
fn live_vbv_kbits(bitrate_kbps: u32) -> u32 {
    (live_maximum_kbps(bitrate_kbps) / 8).max(1)
}

/// The live's encoder: [`order`]'s H.264 entry (live FR-011, H.264 only).
pub fn live_encoder(validated: &[Encoder], preferred: Option<Vendor>) -> Option<Encoder> {
    order(validated, preferred).into_iter().find(|e| e.codec == Codec::H264)
}

/// The mode that keeps an encoder's bitrate, VBR first; none for a VA one whose driver offers only
/// constant quality (some low-power ones, compatibility research R5).
fn bitrate_mode(encoder: &gst::Element) -> Option<&'static str> {
    let modes = gst::glib::EnumClass::with_type(encoder.find_property("rate-control")?.value_type())?;
    ["vbr", "cbr"]
        .into_iter()
        .find(|mode| modes.value_by_nick(mode).is_some())
}

/// NVIDIA's through Direct3D 12 (measured, compatibility research R5); `nv*` takes its place.
fn holds_no_bitrate(family: Option<Family>, vendor: Vendor) -> bool {
    family == Some(Family::D3d12) && vendor == Vendor::Nvidia
}

/// [`configure`] with a key frame every `gop` frames and `maximum` as the peak in kbit/s.
fn configure_with_gop(encoder: &gst::Element, bitrate_kbps: u32, maximum: u32, gop: u32) {
    let family = family(encoder);
    // B-frames shift the picture by their composition offset: `mp4mux` writes no edit list in a
    // fragmented file to cancel it (task T032a). Set even where 0 is the default: x264's presets
    // turn them on (3 in `veryfast`).
    for name in ["bframes", "b-frames"] {
        if encoder.has_property(name) {
            set_option(encoder, name, "0");
        }
    }
    let target = bitrate_kbps.max(1);
    let gop = gop.to_string();
    if family == Some(Family::X264) {
        set_option(encoder, "bitrate", &target.to_string());
        set_option(encoder, "key-int-max", &gop);
        set_option(encoder, "speed-preset", "veryfast");
        // Frame threads hold about one frame per thread (47 frames at 1080p60 on 32 threads):
        // slices keep the latency at the lookahead's 10 frames on any CPU (FR-029).
        set_option(encoder, "sliced-threads", "true");
        set_option(
            encoder,
            "option-string",
            &format!("vbv-maxrate={maximum}:vbv-bufsize={maximum}"),
        );
    } else if family == Some(Family::OpenH264) {
        set_option(encoder, "rate-control", "bitrate");
        set_option(encoder, "bitrate", &(u64::from(target) * 1000).to_string());
        set_option(encoder, "max-bitrate", &(u64::from(maximum) * 1000).to_string());
        set_option(encoder, "gop-size", &gop);
    } else if family == Some(Family::Va) {
        // VA's `bitrate` is the target; in VBR its maximum is the target over the percentage.
        set_option(encoder, "rate-control", bitrate_mode(encoder).unwrap_or("vbr"));
        set_option(encoder, "bitrate", &target.to_string());
        set_option(encoder, "target-percentage", "67");
        set_option(encoder, "key-int-max", &gop);
    } else {
        let rate_control = if family == Some(Family::Nv) {
            "rc-mode"
        } else {
            "rate-control"
        };
        set_option(encoder, rate_control, "vbr");
        set_option(encoder, "bitrate", &target.to_string());
        set_option(encoder, "max-bitrate", &maximum.to_string());
        set_option(encoder, "gop-size", &gop);
        if family == Some(Family::Nv) {
            set_option(encoder, "preset", "p5");
        } else if family == Some(Family::Amf) {
            // `quality` takes twice as long for the same picture, and the iGPU then loses frames at
            // 1080p60 when it slows down (compatibility research R3).
            set_option(encoder, "preset", "balanced");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoder(codec: Codec, element: &'static str, vendor: Vendor) -> Encoder {
        Encoder::new(codec, element, vendor)
    }

    fn software() -> Encoder {
        encoder(Codec::H264, "x264enc", Vendor::Software)
    }

    #[test]
    fn an_encoder_that_does_not_say_its_card_gets_its_makers_first() {
        let cards = [(0x1002, 1), (0x10de, 2), (0x10de, 3)];
        let mut said = encoder(Codec::H264, "amfh264device1enc", Vendor::Amd);
        said.card = Some(Card::Luid(9));
        let nvenc = encoder(Codec::H264, "nvh264enc", Vendor::Nvidia);
        let mut found = [nvenc, said, software()];
        tell_cards(&mut found, &cards);
        let cards = found.map(|encoder| encoder.card);
        assert_eq!(cards, [Some(Card::Luid(2)), Some(Card::Luid(9)), None]);
    }

    #[test]
    fn vendors_by_name() {
        let vendor = |element| Name::parse(element).unwrap().vendor();
        assert_eq!(vendor("nvh264enc"), Some(Vendor::Nvidia));
        assert_eq!(vendor("amfav1enc"), Some(Vendor::Amd));
        assert_eq!(vendor("qsvh265enc"), Some(Vendor::Intel));
        assert_eq!(vendor("x264enc"), Some(Vendor::Software));
        assert_eq!(vendor("openh264enc"), Some(Vendor::Software));
        assert_eq!(vendor("d3d12h264enc"), None);
        assert_eq!(vendor("vah264enc"), None);
        assert_eq!(Vendor::from_pci_id(4318), Some(Vendor::Nvidia));
        assert_eq!(Vendor::from_pci_id(0x1002), Some(Vendor::Amd));
        assert_eq!(Vendor::from_pci_id(0x8086), Some(Vendor::Intel));
        assert_eq!(Vendor::from_pci_id(0x1414), None);
    }

    #[test]
    fn names_of_second_cards_and_low_power_encoders() {
        let parsed = |element| Name::parse(element).map(|n| (n.family, n.codec, n.low_power, n.device));
        for (element, expected) in [
            ("nvh264enc", (Family::Nv, Codec::H264, false, 0)),
            ("nvav1device2enc", (Family::Nv, Codec::Av1, false, 2)),
            ("amfh265device1enc", (Family::Amf, Codec::Hevc, false, 1)),
            ("qsvh264device1enc", (Family::Qsv, Codec::H264, false, 1)),
            ("d3d12h264device1enc", (Family::D3d12, Codec::H264, false, 1)),
            ("vah264lpenc", (Family::Va, Codec::H264, true, 0)),
            ("varenderD129h265enc", (Family::Va, Codec::Hevc, false, 129)),
            ("varenderD129av1lpenc", (Family::Va, Codec::Av1, true, 129)),
            ("vadevice1h264enc", (Family::Va, Codec::H264, false, 1)),
        ] {
            assert_eq!(parsed(element), Some(expected), "{element}");
        }
        for other in [
            "nvautogpuh264enc",
            "nvd3d11h264enc",
            "nvcudah264enc",
            "nvh264lpenc",
            "nvh264deviceenc",
            "nvdevice1h264enc",
            "varenderDh264enc",
            "vah264device1enc",
            "vajpegenc",
            "vavp9enc",
            "vah264dec",
            "d3d12h265enc",
            "mfh264enc",
            "vulkanh264enc",
            "x265enc",
            "svtav1enc",
            "enc",
            "",
        ] {
            assert_eq!(parsed(other), None, "{other}");
        }
    }

    /// The table's names from simulated registries, given as (element, vendor).
    fn ordered(validated: &[(&'static str, Vendor)], preferred: Option<Vendor>) -> Vec<String> {
        let validated: Vec<_> = validated
            .iter()
            .map(|(element, vendor)| encoder(Name::parse(element).unwrap().codec, element, *vendor))
            .collect();
        order(&validated, preferred).into_iter().map(|e| e.element).collect()
    }

    #[test]
    fn low_power_encoders_come_after_the_normal_ones_of_the_maker() {
        use Vendor::{Amd, Intel, Software};
        // Meteor Lake's driver has only these.
        let only_low_power = [("vah264lpenc", Intel), ("vah265lpenc", Intel), ("x264enc", Software)];
        assert_eq!(ordered(&only_low_power, Some(Intel)), ["vah264lpenc", "vah265lpenc"]);
        assert_eq!(
            ordered(&[("vah264lpenc", Intel), ("vah264enc", Intel)], Some(Intel)),
            ["vah264enc"]
        );
        assert_eq!(
            ordered(&[("vah264lpenc", Intel), ("qsvh264enc", Intel)], Some(Intel)),
            ["qsvh264enc"]
        );
        // The maker comes first.
        assert_eq!(
            ordered(&[("varenderD129h264enc", Amd), ("vah264lpenc", Intel)], Some(Intel)),
            ["vah264lpenc"]
        );
    }

    #[test]
    fn the_first_card_of_a_maker_comes_first() {
        use Vendor::{Amd, Intel, Nvidia};
        assert_eq!(
            ordered(&[("nvh264device1enc", Nvidia), ("nvh264enc", Nvidia)], None),
            ["nvh264enc"]
        );
        // The second card is taken for what the first does not have.
        assert_eq!(
            ordered(
                &[
                    ("amfh264enc", Amd),
                    ("amfh264device1enc", Amd),
                    ("amfav1device1enc", Amd)
                ],
                None
            ),
            ["amfh264enc", "amfav1device1enc"]
        );
        // Two makers: the presenting GPU's, wherever its number.
        let two = [("vah264enc", Intel), ("varenderD129h264enc", Amd)];
        assert_eq!(ordered(&two, Some(Amd)), ["varenderD129h264enc"]);
        assert_eq!(ordered(&two, Some(Intel)), ["vah264enc"]);
        let numbers = [("varenderD130h264enc", Amd), ("varenderD129h264enc", Amd)];
        assert_eq!(ordered(&numbers, None), ["varenderD129h264enc"]);
    }

    #[test]
    fn the_limit_is_the_elements_under_the_formats_ceiling() {
        gst::init().unwrap();
        let limit_of = |caps: &str, codec, vendor| {
            let caps: gst::Caps = caps.parse().unwrap();
            limit(&caps, ceiling(codec, vendor, None))
        };
        let h264 = |caps| limit_of(caps, Codec::H264, Vendor::Nvidia);
        // One that says 8192 for all.
        let all = "video/x-raw, width=[64, 8192], height=[64, 8192]";
        assert_eq!(h264(all), (4096, 4096));
        assert_eq!(limit_of(all, Codec::Hevc, Vendor::Nvidia), (8192, 8192));
        assert_eq!(limit_of(all, Codec::Hevc, Vendor::Amd), (8192, 4352));
        // None told, or no limit in what is told.
        assert_eq!(h264("video/x-raw, format=NV12"), (4096, 4096));
        assert_eq!(h264("ANY"), (4096, 4096));
        assert_eq!(
            limit_of(
                "video/x-raw, width=[1, max], height=[1, max]",
                Codec::H264,
                Vendor::Software
            ),
            (16384, 16384)
        );
        // The longest side for both.
        let both = "video/x-raw, width=[16, 8192], height=[16, 8192]";
        assert_eq!(limit_of(both, Codec::Av1, Vendor::Amd), (8192, 4352));
        // An older card says less, and the widest of its structures counts.
        assert_eq!(h264("video/x-raw, width=[1, 2048], height=[1, 1152]"), (2048, 1152));
        assert_eq!(
            h264("video/x-raw, width=1920, height=1080; video/x-raw, width={1280, 3840}, height=[1, 2160]"),
            (3840, 2160)
        );
        let open = encoder(Codec::H264, "openh264enc", Vendor::Software);
        assert_eq!(open.limit, (3840, 2160));
    }

    #[test]
    fn nvidia_s_direct3d_12_encoder_holds_no_bitrate() {
        assert!(holds_no_bitrate(Some(Family::D3d12), Vendor::Nvidia));
        assert!(!holds_no_bitrate(Some(Family::D3d12), Vendor::Amd));
        assert!(!holds_no_bitrate(Some(Family::Nv), Vendor::Nvidia));
    }

    #[test]
    fn the_variable_keeps_one_maker() {
        assert_eq!(only("software"), Some(Vendor::Software));
        assert_eq!(only("AMD"), Some(Vendor::Amd));
        assert_eq!(only("nvidia"), Some(Vendor::Nvidia));
        assert_eq!(only("Intel"), Some(Vendor::Intel));
        assert_eq!(only("matrox"), None);
        assert_eq!(only(""), None);
    }

    #[test]
    fn maintainers_pc_takes_nvidia_for_every_format() {
        let validated = [
            encoder(Codec::H264, "nvh264enc", Vendor::Nvidia),
            encoder(Codec::H264, "amfh264enc", Vendor::Amd),
            encoder(Codec::H264, "d3d12h264enc", Vendor::Nvidia),
            software(),
            encoder(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
            encoder(Codec::Hevc, "amfh265enc", Vendor::Amd),
            encoder(Codec::Av1, "nvav1enc", Vendor::Nvidia),
            encoder(Codec::Av1, "amfav1enc", Vendor::Amd),
        ];
        let table = order(&validated, Some(Vendor::Nvidia));
        assert_eq!(
            table.iter().map(|e| e.element.as_str()).collect::<Vec<_>>(),
            ["nvh264enc", "nvh265enc", "nvav1enc"]
        );
        assert!(table.iter().all(|e| e.vendor == Vendor::Nvidia));
    }

    #[test]
    fn cachyos_has_no_av1() {
        let validated = [
            encoder(Codec::H264, "nvh264enc", Vendor::Nvidia),
            software(),
            encoder(Codec::H264, "openh264enc", Vendor::Software),
            encoder(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
        ];
        let table = order(&validated, Some(Vendor::Nvidia));
        assert_eq!(
            table.iter().map(|e| (e.codec, e.element.as_str())).collect::<Vec<_>>(),
            [(Codec::H264, "nvh264enc"), (Codec::Hevc, "nvh265enc")]
        );
    }

    #[test]
    fn the_presenting_gpu_comes_first() {
        let validated = [
            encoder(Codec::H264, "nvh264enc", Vendor::Nvidia),
            encoder(Codec::H264, "amfh264enc", Vendor::Amd),
            encoder(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
            encoder(Codec::Av1, "nvav1enc", Vendor::Nvidia),
            encoder(Codec::Av1, "qsvav1enc", Vendor::Intel),
        ];
        let table = order(&validated, Some(Vendor::Amd));
        assert_eq!(
            table.iter().map(|e| e.element.as_str()).collect::<Vec<_>>(),
            ["amfh264enc", "nvh265enc", "nvav1enc"]
        );
        // With no NVIDIA, AMD comes before Intel.
        let table = order(
            &[
                encoder(Codec::Av1, "qsvav1enc", Vendor::Intel),
                encoder(Codec::Av1, "amfav1enc", Vendor::Amd),
            ],
            None,
        );
        assert_eq!(table[0].element, "amfav1enc");
    }

    #[test]
    fn without_hardware_only_h264_software_is_left() {
        let validated = [encoder(Codec::H264, "openh264enc", Vendor::Software), software()];
        let table = order(&validated, Some(Vendor::Nvidia));
        assert_eq!(table, [software()]);
        assert!(order(&[], None).is_empty());
        // A software entry never stands for another format.
        let odd = [encoder(Codec::Hevc, "x265enc", Vendor::Software)];
        assert!(order(&odd, None).is_empty());
    }

    #[test]
    fn a_failed_encoder_gives_its_place_to_the_next() {
        let mut validated = vec![
            encoder(Codec::H264, "nvh264enc", Vendor::Nvidia),
            encoder(Codec::H264, "amfh264enc", Vendor::Amd),
            software(),
            encoder(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
        ];
        mark_failed(&mut validated, "nvh264enc");
        let table = order(&validated, Some(Vendor::Nvidia));
        assert_eq!(
            table.iter().map(|e| e.element.as_str()).collect::<Vec<_>>(),
            ["amfh264enc", "nvh265enc"]
        );
        mark_failed(&mut validated, "amfh264enc");
        assert_eq!(order(&validated, Some(Vendor::Nvidia))[0], software());
    }

    /// An error of `gstnvencoder.cpp` as it comes on the bus: only the debug text tells them apart.
    fn nvenc(text: &str) -> Failure {
        let error = gst::glib::Error::new(gst::StreamError::Encode, "Could not encode stream.");
        let debug = format!(
            "../sys/nvcodec/gstnvencoder.cpp(1281): gst_nv_encoder_init_session (): \
             /GstPipeline:recording/GstNvH264Enc:nvh264enc0:\n{text}"
        );
        failure(&error, &debug)
    }

    #[test]
    fn a_failure_of_the_hardware_or_the_driver_repeats() {
        for text in [
            "Failed to init encoder, status: NV_ENC_ERR_NO_ENCODE_DEVICE (1)",
            "Failed to init encoder, status: NV_ENC_ERR_UNSUPPORTED_DEVICE (2)",
            "Failed to init encoder, status: NV_ENC_ERR_UNSUPPORTED_PARAM (12)",
            "Failed to init encoder, status: NV_ENC_ERR_INVALID_VERSION (15)",
            "Failed to init encoder, status: NV_ENC_ERR_UNIMPLEMENTED (22)",
            "Failed to set format",
        ] {
            assert_eq!(nvenc(text), Failure::Repeats, "{text}");
        }
        let refused = gst::glib::Error::new(gst::CoreError::Negotiation, "GStreamer error: negotiation problem.");
        assert_eq!(failure(&refused, "encoder not initialized"), Failure::Repeats);
    }

    #[test]
    fn any_other_failure_is_passing() {
        for text in [
            // Every session in use: refused at open, or at init with one of the next two.
            "Failed to open session",
            "Failed to init encoder, status: NV_ENC_ERR_OUT_OF_MEMORY (10)",
            "Failed to init encoder, status: NV_ENC_ERR_INCOMPATIBLE_CLIENT_KEY (21)",
            "Failed to init encoder, status: NV_ENC_ERR_INVALID_PARAM (8)",
            "Failed to init encoder, status: NV_ENC_ERR_GENERIC (20)",
            "Failed to lock bitstream, status: NV_ENC_ERR_DEVICE_NOT_EXIST (5)",
            "Failed to open device",
            "Failed to init encoder, status: Unknown (99)",
            "a text not seen before",
            "",
        ] {
            assert_eq!(nvenc(text), Failure::Passing, "{text}");
        }
        let open = gst::glib::Error::new(gst::LibraryError::Init, "Could not initialize supporting library.");
        assert_eq!(failure(&open, "Failed to open encoder"), Failure::Passing);
    }

    #[test]
    fn x264_is_configured_for_variable_bitrate() {
        if gst::init().is_err() || gst::ElementFactory::find("x264enc").is_none() {
            return;
        }
        let x264 = gst::ElementFactory::make("x264enc").build().unwrap();
        configure(&x264, 12_000, 60);
        assert_eq!(x264.property::<u32>("bitrate"), 12_000);
        assert_eq!(x264.property::<u32>("key-int-max"), 60);
        assert!(x264.property::<bool>("sliced-threads"));
        assert_eq!(
            x264.property::<String>("option-string"),
            "vbv-maxrate=18000:vbv-bufsize=18000"
        );
    }

    /// The profile that comes out, as the pipelines link it: a recording's and a live's.
    #[test]
    fn h264_is_encoded_in_the_high_profile() {
        if gst::init().is_err() {
            return;
        }
        load_media_foundation();
        for element in ["x264enc", "nvh264enc", "amfh264enc"] {
            let (_, checked) = check(element, None, |_| None, Duration::from_secs(10));
            if checked.is_err() {
                continue;
            }
            for live in [false, true] {
                let pipeline = gst::Pipeline::new();
                let source = gst::parse::bin_from_description(
                    "videotestsrc num-buffers=5 ! \
                     capsfilter caps=video/x-raw,format=NV12,width=1280,height=720,framerate=30/1",
                    true,
                )
                .unwrap();
                let encoder = gst::ElementFactory::make(element).build().unwrap();
                if live {
                    configure_live(&encoder, 4000, 30);
                } else {
                    configure(&encoder, 4000, 30);
                }
                let profile = high_profile(&encoder).unwrap().expect("it has the profile");
                let parse = gst::ElementFactory::make("h264parse").build().unwrap();
                let sink = gst_app::AppSink::builder().sync(false).build();
                let chain = [
                    source.upcast_ref(),
                    &encoder,
                    &profile,
                    &parse,
                    sink.upcast_ref::<gst::Element>(),
                ];
                pipeline.add_many(chain).unwrap();
                gst::Element::link_many(chain).unwrap();
                pipeline.set_state(gst::State::Playing).unwrap();
                let sample = sink.try_pull_sample(gst::ClockTime::from_seconds(10)).expect(element);
                let _ = pipeline.set_state(gst::State::Null);
                // `avcC`: version, then the stream's own profile; 100 is High.
                let codec = sample.caps().unwrap().structure(0).unwrap();
                let profile = codec.get::<gst::Buffer>("codec_data").map_or_else(
                    |_| codec.get::<String>("profile").unwrap(),
                    |data| data.map_readable().unwrap()[1].to_string(),
                );
                assert!(
                    profile == "100" || profile == "high",
                    "{element}, live {live}: {profile}"
                );
            }
        }
    }

    #[test]
    fn the_live_takes_the_h264_entry() {
        let validated = [
            encoder(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
            encoder(Codec::H264, "amfh264enc", Vendor::Amd),
            encoder(Codec::H264, "nvh264enc", Vendor::Nvidia),
            software(),
        ];
        let pick = |validated: &[Encoder]| live_encoder(validated, Some(Vendor::Nvidia));
        assert_eq!(
            pick(&validated),
            Some(encoder(Codec::H264, "nvh264enc", Vendor::Nvidia))
        );
        assert_eq!(
            pick(&validated[2..]),
            Some(encoder(Codec::H264, "nvh264enc", Vendor::Nvidia))
        );
        assert_eq!(pick(&validated[3..]), Some(software()));
        // A table with no H.264 has no live encoder, even with another format left.
        assert_eq!(pick(&validated[..1]), None);
    }

    #[test]
    fn a_second_of_the_largest_frames_holds_a_live_s_peak() {
        for (kbps, fps) in [(1500, 30), (9000, 60), (50_000, 120)] {
            let (key, other) = live_frame_bytes(kbps, fps);
            let second = f64::from(key) + f64::from(other) * f64::from(fps - 1);
            let times = second * 8.0 / 1000.0 / f64::from(kbps);
            assert!((1.4..=1.5).contains(&times), "{kbps} kb/s at {fps}: {times:.2}");
            assert!(key > other);
        }
    }

    /// Every switch of [`live_switches`] exists on its element and takes its value, and the GOP is
    /// 2 s, on the encoders registered here (the others are skipped).
    #[test]
    fn live_settings_exist_on_each_registered_element() {
        if gst::init().is_err() {
            return;
        }
        load_media_foundation();
        for (parsed, factory) in candidates() {
            if parsed.codec != Codec::H264 {
                continue;
            }
            let name = factory.name();
            let switches = live_switches(parsed.family);
            let element = factory.create().build().unwrap();
            configure_live(&element, 6000, 60);
            for (property, value) in switches {
                let spec = element
                    .find_property(property)
                    .unwrap_or_else(|| panic!("{name} has no {property}"));
                let expected = gst::glib::Value::deserialize(value, spec.value_type())
                    .unwrap_or_else(|_| panic!("{name}: {property}={value} is not a valid value"));
                assert_eq!(
                    element.property_value(property).serialize().ok(),
                    expected.serialize().ok(),
                    "{name}: {property}"
                );
            }
            let gop = ["key-int-max", "gop-size"]
                .into_iter()
                .find(|p| element.find_property(p).is_some())
                .unwrap_or_else(|| panic!("{name} has no GOP property"));
            let gop = element.property_value(gop).serialize().unwrap();
            assert_eq!(gop.as_str(), "120", "{name}: GOP of 2 s at 60 fps");
        }
    }

    #[test]
    fn x264_live_keeps_the_recordings_rate_control() {
        if gst::init().is_err() || gst::ElementFactory::find("x264enc").is_none() {
            return;
        }
        let x264 = gst::ElementFactory::make("x264enc").build().unwrap();
        configure_live(&x264, 6000, 30);
        assert_eq!(x264.property::<u32>("bitrate"), 6000);
        assert_eq!(x264.property::<u32>("key-int-max"), 60);
        assert_eq!(x264.property::<u32>("bframes"), 0);
        assert!(x264.property::<bool>("sliced-threads"));
        // The live's VBV: an eighth of a second of the 8000 kb/s maximum.
        assert_eq!(
            x264.property::<String>("option-string"),
            "vbv-maxrate=8000:vbv-bufsize=1000"
        );
    }

    #[test]
    fn the_live_bounds_nvencs_frame_size_and_the_recording_does_not() {
        if gst::init().is_err() || gst::ElementFactory::find("nvh264enc").is_none() {
            return;
        }
        let live = gst::ElementFactory::make("nvh264enc").build().unwrap();
        configure_live(&live, 8000, 60);
        assert_eq!(live.property::<u32>("vbv-buffer-size"), 1333);
        let recording = gst::ElementFactory::make("nvh264enc").build().unwrap();
        configure(&recording, 8000, 60);
        assert_eq!(recording.property::<u32>("vbv-buffer-size"), 0);
    }

    #[test]
    fn nvenc_recordings_use_adaptive_quantization_and_the_live_does_not() {
        if gst::init().is_err() {
            return;
        }
        for element in ["nvh264enc", "nvh265enc", "nvav1enc"] {
            if gst::ElementFactory::find(element).is_none() {
                continue;
            }
            let recording = gst::ElementFactory::make(element).build().unwrap();
            configure(&recording, 8000, 60);
            assert!(recording.property::<bool>("spatial-aq"), "{element}");
            assert!(recording.property::<bool>("temporal-aq"), "{element}");
            let live = gst::ElementFactory::make(element).build().unwrap();
            configure_live(&live, 8000, 60);
            assert!(!live.property::<bool>("spatial-aq"), "{element}");
            assert!(!live.property::<bool>("temporal-aq"), "{element}");
        }
    }

    #[test]
    fn the_live_vbv_is_an_eighth_of_a_second_of_the_maximum() {
        assert_eq!(live_vbv_kbits(8000), 1333);
        assert_eq!(live_vbv_kbits(6000), 1000);
        assert_eq!(live_vbv_kbits(0), 1);
        // 1 s of it and the VBV: 1.5 times the target.
        assert_eq!(live_maximum_kbps(6000) + live_vbv_kbits(6000), 9000);
    }

    /// The most a live's encoder gives over any 1 s, as a multiple of its bitrate: 2 s of a still
    /// picture, for it to save bits, then 3 s of noise. The noise is made at a quarter of the size:
    /// at the full one, the least AMD's gives (QP 51) is already over the limit (1080p60:
    /// 11 Mb/s for 9), whatever its settings.
    fn noise_peak(element: &str, (width, height, fps): (i32, i32, i32), kbps: u32) -> f64 {
        let description = format!(
            "videotestsrc name=source pattern=black num-buffers={} ! \
             video/x-raw,format=NV12,width={},height={},framerate={fps}/1 ! videobalance contrast=0.25 ! videoscale ! \
             video/x-raw,format=NV12,width={width},height={height} ! videoconvert ! \
             {element} name=encoder ! appsink name=sink sync=false",
            fps * 5,
            width / 8 * 2,
            height / 8 * 2,
        );
        let pipeline = gst::parse::launch(&description)
            .unwrap()
            .downcast::<gst::Pipeline>()
            .unwrap();
        configure_live(&pipeline.by_name("encoder").unwrap(), kbps, fps as u32);
        let source = pipeline.by_name("source").unwrap();
        let changed = source.clone();
        let made = std::sync::atomic::AtomicI32::new(1);
        source
            .static_pad("src")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                if made.fetch_add(1, Ordering::Relaxed) == fps * 2 {
                    set_option(&changed, "pattern", "snow");
                }
                gst::PadProbeReturn::Ok
            });
        pipeline.set_state(gst::State::Playing).unwrap();
        let sink = pipeline
            .by_name("sink")
            .unwrap()
            .downcast::<gst_app::AppSink>()
            .unwrap();
        let mut sizes = Vec::new();
        while let Ok(sample) = sink.pull_sample() {
            sizes.push(sample.buffer().unwrap().size());
        }
        let error = pipeline.bus().unwrap().pop_filtered(&[gst::MessageType::Error]);
        pipeline.set_state(gst::State::Null).unwrap();
        assert!(error.is_none(), "{element} {width}x{height}@{fps}: {error:?}");
        assert_eq!(sizes.len(), fps as usize * 5, "{element} {width}x{height}@{fps}");
        let most = sizes
            .windows(fps as usize)
            .map(|w| w.iter().sum::<usize>())
            .max()
            .unwrap();
        most as f64 * 8.0 / 1000.0 / f64::from(kbps)
    }

    /// The first encoder of each kind here that a live may use and its software one. Without `openh264enc`, the
    /// last resort: it does not hold its maximum (up to 2.2 times, compatibility research R5).
    fn live_elements() -> Vec<String> {
        load_media_foundation();
        candidates()
            .into_iter()
            .filter(|(name, _)| name.codec == Codec::H264 && name.family != Family::OpenH264)
            .map(|(_, factory)| factory.name().to_string())
            .filter(|element| check(element, None, |_| None, OPEN_LIMIT).1.is_ok())
            .collect()
    }

    /// The live's settings that are quick to encode; the rest in the ignored one.
    #[test]
    fn x264_holds_a_live_s_peaks() {
        gst::init().unwrap();
        if gst::ElementFactory::find("x264enc").is_none() {
            return;
        }
        for (size, kbps) in [((854, 480, 30), 1500), ((1280, 720, 30), 3000)] {
            let peak = noise_peak("x264enc", size, kbps);
            assert!(peak <= 1.5, "{size:?} at {kbps} kb/s: {peak:.2} times");
        }
    }

    /// The automatic settings at which `element` passes 1.5 times the bitrate.
    fn settings_over(element: &str) -> Vec<String> {
        let mut over = Vec::new();
        for (width, height) in [(854, 480), (1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            for fps in [30, 60, 120] {
                let kbps = crate::bitrate::live_auto_kbps(height as u32, fps as u32);
                let peak = noise_peak(element, (width, height, fps), kbps);
                println!("{element} {width}x{height}@{fps} {kbps} kb/s: {peak:.2}");
                if peak > 1.5 {
                    over.push(format!("{element} {width}x{height}@{fps}: {peak:.2}"));
                }
            }
        }
        over
    }

    /// Every live setting, each maker's encoder here (FR-007).
    #[test]
    #[ignore = "encodes on the real encoders for a minute"]
    fn every_encoder_holds_a_live_s_peaks() {
        gst::init().unwrap();
        // One thread each: they are different hardware, but for the d3d12 ones.
        let over: Vec<String> = std::thread::scope(|scope| {
            let runs: Vec<_> = live_elements()
                .into_iter()
                .map(|element| scope.spawn(move || settings_over(&element)))
                .collect();
            runs.into_iter().flat_map(|run| run.join().unwrap()).collect()
        });
        assert!(over.is_empty(), "{over:#?}");
    }

    #[test]
    fn software_h264_passes_its_check() {
        if gst::init().is_err() {
            return;
        }
        for element in ["x264enc", "openh264enc"] {
            if gst::ElementFactory::find(element).is_some() {
                assert_eq!(
                    check(element, None, |_| None, OPEN_LIMIT).1,
                    Ok(Vendor::Software),
                    "{element}"
                );
            }
        }
    }

    /// Encoders that wait at one step and give a key frame for each frame. A type each: GStreamer
    /// keeps one factory per type.
    mod slow {
        use std::sync::{LazyLock, Once};
        use std::time::Duration;

        use gst::glib;
        use gst_video::prelude::*;
        use gst_video::subclass::prelude::*;

        pub(super) const OPENS_IN_3_S: &str = "cxopensin3s";
        pub(super) const NEVER_OPENS: &str = "cxneveropens";
        pub(super) const ENCODES_IN_2_S: &str = "cxencodesin2s";

        macro_rules! slow_encoder {
            ($module:ident, $name:literal, $opening:expr, $encoding:expr) => {
                pub(super) mod $module {
                    use super::*;

                    #[derive(Default)]
                    pub(crate) struct Slow;

                    #[glib::object_subclass]
                    impl ObjectSubclass for Slow {
                        const NAME: &'static str = $name;
                        type Type = SlowEncoder;
                        type ParentType = gst_video::VideoEncoder;
                    }

                    glib::wrapper! {
                        pub(crate) struct SlowEncoder(ObjectSubclass<Slow>)
                            @extends gst_video::VideoEncoder, gst::Element, gst::Object;
                    }

                    impl ObjectImpl for Slow {}
                    impl GstObjectImpl for Slow {}

                    impl ElementImpl for Slow {
                        fn metadata() -> Option<&'static gst::subclass::ElementMetadata> {
                            Some(&METADATA)
                        }

                        fn pad_templates() -> &'static [gst::PadTemplate] {
                            &TEMPLATES
                        }
                    }

                    impl VideoEncoderImpl for Slow {
                        fn set_format(
                            &self,
                            state: &gst_video::VideoCodecState<'static, gst_video::video_codec_state::Readable>,
                        ) -> Result<(), gst::LoggableError> {
                            std::thread::sleep($opening);
                            let encoder = self.obj();
                            let coded = gst::Caps::new_empty_simple("video/x-slow");
                            let output = encoder
                                .set_output_state(coded, Some(state))
                                .map_err(|_| gst::loggable_error!(gst::CAT_RUST, "no output state"))?;
                            encoder
                                .negotiate(output)
                                .map_err(|_| gst::loggable_error!(gst::CAT_RUST, "not negotiated"))
                        }

                        fn handle_frame(
                            &self,
                            mut frame: gst_video::VideoCodecFrame,
                        ) -> Result<gst::FlowSuccess, gst::FlowError> {
                            std::thread::sleep($encoding);
                            frame.set_output_buffer(gst::Buffer::with_size(64).unwrap());
                            frame.set_flags(gst_video::VideoCodecFrameFlags::SYNC_POINT);
                            self.obj().finish_frame(frame)
                        }
                    }
                }
            };
        }

        static METADATA: LazyLock<gst::subclass::ElementMetadata> = LazyLock::new(|| {
            gst::subclass::ElementMetadata::new("Slow encoder", "Encoder/Video", "For tests", "CapturaX")
        });
        static TEMPLATES: LazyLock<Vec<gst::PadTemplate>> = LazyLock::new(|| {
            let template = |name, direction, caps| {
                let caps = gst::Caps::new_empty_simple(caps);
                gst::PadTemplate::new(name, direction, gst::PadPresence::Always, &caps).unwrap()
            };
            vec![
                template("sink", gst::PadDirection::Sink, "video/x-raw"),
                template("src", gst::PadDirection::Src, "video/x-slow"),
            ]
        });

        slow_encoder!(opening, "CapturaxOpensIn3s", Duration::from_secs(3), Duration::ZERO);
        // An hour stands for ever: no test waits for it.
        slow_encoder!(stuck, "CapturaxNeverOpens", Duration::from_secs(3600), Duration::ZERO);
        slow_encoder!(encoding, "CapturaxEncodesIn2s", Duration::ZERO, Duration::from_secs(2));

        /// Makes them available, once for all the tests.
        pub(super) fn register() {
            static ONCE: Once = Once::new();
            ONCE.call_once(|| {
                gst::init().unwrap();
                for (name, kind) in [
                    (OPENS_IN_3_S, opening::SlowEncoder::static_type()),
                    (NEVER_OPENS, stuck::SlowEncoder::static_type()),
                    (ENCODES_IN_2_S, encoding::SlowEncoder::static_type()),
                ] {
                    gst::Element::register(None, name, gst::Rank::NONE, kind).unwrap();
                }
            });
        }
    }

    #[test]
    fn a_slow_opening_does_not_count_as_encoding() {
        slow::register();
        let started = Instant::now();
        assert_eq!(
            check(slow::OPENS_IN_3_S, Some(Vendor::Nvidia), |_| None, OPEN_LIMIT).1,
            Ok(Vendor::Nvidia)
        );
        assert!(started.elapsed() >= Duration::from_secs(3));
    }

    #[test]
    fn an_encoder_that_never_opens_does_not_hold_the_next() {
        slow::register();
        let limit = Duration::from_millis(300);
        let error = check(slow::NEVER_OPENS, None, |_| None, limit).1.unwrap_err();
        assert_eq!(error, "not open within 300 ms");
        // Its thread is still stuck, and another encoder passes.
        assert!(check(slow::OPENS_IN_3_S, None, |_| None, OPEN_LIMIT).1.is_ok());
    }

    #[test]
    fn an_open_encoder_has_1_s_to_encode() {
        slow::register();
        let error = check(slow::ENCODES_IN_2_S, None, |_| None, OPEN_LIMIT).1.unwrap_err();
        assert_eq!(error, "no key frame within 1000 ms of opening");
    }

    /// This computer's table, printed (`cargo test -p capturax-record -- --ignored --nocapture`).
    #[test]
    #[ignore = "probes the real encoders"]
    fn probe_this_computer() {
        let (sender, receiver) = mpsc::channel();
        let started = Instant::now();
        probe_encoders(
            Some(Vendor::Nvidia),
            |_| None,
            move |validated| {
                let _ = sender.send(validated);
            },
        );
        let validated = receiver.recv().unwrap();
        println!("{} ms: validated {validated:?}", started.elapsed().as_millis());
        println!("table {:?}", order(&validated, Some(Vendor::Nvidia)));
    }

    /// NVENC still opens after a Media Foundation element is made, as the preview's
    /// `mfvideosrc` does after the probe (research R4 "Media Foundation first").
    #[test]
    #[ignore = "needs an NVIDIA GPU on Windows"]
    fn nvenc_survives_media_foundation() {
        gst::init().unwrap();
        let validated = validate_all(Some(Vendor::Nvidia), |_| None, None);
        let nvenc: Vec<_> = validated.iter().filter(|e| e.element.starts_with("nv")).collect();
        assert!(!nvenc.is_empty(), "no NVENC validated: {validated:?}");
        let _source = gst::ElementFactory::make("mfvideosrc").build().unwrap();
        for e in nvenc {
            assert_eq!(
                check(&e.element, None, |_| None, OPEN_LIMIT).1,
                Ok(Vendor::Nvidia),
                "{}",
                e.element
            );
        }
    }
}
