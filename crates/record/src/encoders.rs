//! Encoder table, validation and order (research R4, data-model.md "Encoder table").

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Encoder {
    pub codec: Codec,
    /// The GStreamer element's factory name.
    pub element: &'static str,
    pub vendor: Vendor,
}

/// The candidates per format, best first: research R4's Windows and Linux columns in one list.
/// Each system registers only its own (`amf*` and `d3d12*` on Windows, `va*` on Linux), and
/// [`order`] ranks by vendor first, so the result is each column's.
pub const CANDIDATES: &[(Codec, &[&str])] = &[
    (
        Codec::H264,
        &[
            "nvh264enc",
            "amfh264enc",
            "vah264enc",
            "qsvh264enc",
            "d3d12h264enc",
            "x264enc",
            "openh264enc",
        ],
    ),
    (Codec::Hevc, &["nvh265enc", "amfh265enc", "vah265enc", "qsvh265enc"]),
    (Codec::Av1, &["nvav1enc", "amfav1enc", "vaav1enc", "qsvav1enc"]),
];

/// The vendor told by an element's name; none for `va*` and `d3d12*`, which take the vendor of
/// the adapter they open (see [`adapter_vendor`]).
pub fn vendor_by_name(element: &str) -> Option<Vendor> {
    if element.starts_with("nv") {
        Some(Vendor::Nvidia)
    } else if element.starts_with("amf") {
        Some(Vendor::Amd)
    } else if element.starts_with("qsv") {
        Some(Vendor::Intel)
    } else if matches!(element, "x264enc" | "openh264enc") {
        Some(Vendor::Software)
    } else {
        None
    }
}

/// The vendor of the adapter a `d3d12*` or `va*` element opened: `d3d12*` says its DXGI
/// `vendor-id`; `va*` has no such property, so its long name is searched for the driver's
/// vendor, else it is taken to be the presenting GPU's (the first VA device usually is).
fn adapter_vendor(element: &gst::Element, preferred: Option<Vendor>) -> Option<Vendor> {
    if element.find_property("vendor-id").is_some() {
        return Vendor::from_pci_id(element.property::<u32>("vendor-id"));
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
/// vendor (`preferred`, the presenting GPU's, first, then NVIDIA, AMD, Intel; candidate order
/// within a vendor); Software only for H.264 when no hardware H.264 works. In [`Codec::ALL`]'s
/// order.
pub fn order(validated: &[Encoder], preferred: Option<Vendor>) -> Vec<Encoder> {
    let preferred = preferred.filter(|v| *v != Vendor::Software);
    Codec::ALL
        .into_iter()
        .filter_map(|codec| {
            let position = |e: &Encoder| {
                CANDIDATES
                    .iter()
                    .find(|(c, _)| *c == codec)
                    .and_then(|(_, list)| list.iter().position(|name| *name == e.element))
                    .unwrap_or(usize::MAX)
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
            hardware.or_else(software).copied()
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

/// Set to `software` to keep only the Software encoder (SC-010).
pub const ENCODER_VARIABLE: &str = "CAPTURAX_ENCODER";

/// Frames each candidate encodes in its check.
const CHECK_FRAMES: u32 = 10;
/// A candidate that gives no key frame within this is left out.
const CHECK_LIMIT: Duration = Duration::from_secs(1);

/// Validates the encoders on a worker thread (research R4): each registered candidate encodes
/// [`CHECK_FRAMES`] frames of 1280 × 720 test video and is kept when a key frame comes out
/// within [`CHECK_LIMIT`]. `preferred` is the presenting GPU's vendor (it tells the vendor of a
/// `va*` element whose name does not). `CAPTURAX_ENCODER=software` checks only the Software
/// ones. Calls `on_ready` once with the validated encoders; [`order`] makes the table from them.
pub fn probe_encoders(preferred: Option<Vendor>, on_ready: impl FnOnce(Vec<Encoder>) + Send + 'static) {
    let software_only = std::env::var(ENCODER_VARIABLE).is_ok_and(|v| v.eq_ignore_ascii_case("software"));
    let spawned = std::thread::Builder::new().name("encoder-probe".into()).spawn(move || {
        let started = Instant::now();
        let validated = validate_all(preferred, software_only);
        log::info!(
            "encoders: {} in {} ms (preferred {preferred:?}{})",
            order(&validated, preferred)
                .iter()
                .map(|e| format!("{:?} {} {:?}", e.codec, e.element, e.vendor))
                .collect::<Vec<_>>()
                .join(", "),
            started.elapsed().as_millis(),
            if software_only { ", software only" } else { "" },
        );
        on_ready(validated);
    });
    if let Err(e) = spawned {
        log::error!("encoders: no probe thread: {e}");
    }
}

/// Every registered candidate that passes its check.
fn validate_all(preferred: Option<Vendor>, software_only: bool) -> Vec<Encoder> {
    if let Err(e) = gst::init() {
        log::error!("encoders: GStreamer: {e}");
        return Vec::new();
    }
    load_media_foundation();
    let mut validated = Vec::new();
    for (codec, list) in CANDIDATES {
        for element in *list {
            if software_only && vendor_by_name(element) != Some(Vendor::Software) {
                continue;
            }
            if gst::ElementFactory::find(element).is_none() {
                continue;
            }
            match check(element, preferred) {
                Ok(vendor) => validated.push(Encoder {
                    codec: *codec,
                    element,
                    vendor,
                }),
                Err(reason) => log::info!("encoders: {element} left out: {reason}"),
            }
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

/// Encodes test frames with `element`; its vendor when a key frame comes out in time.
fn check(element: &str, preferred: Option<Vendor>) -> Result<Vendor, String> {
    let started = Instant::now();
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
    configure(&encoder, 4000, 30);
    let sink = gst_app::AppSink::builder().sync(false).build();
    let pipeline = gst::Pipeline::new();
    let chain = [&source, &filter, &convert, &encoder, sink.upcast_ref::<gst::Element>()];
    pipeline.add_many(chain).map_err(|e| e.to_string())?;
    gst::Element::link_many(chain).map_err(|e| e.to_string())?;

    let (sender, receiver) = mpsc::channel();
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
    let result = (|| {
        pipeline.set_state(gst::State::Playing).map_err(|e| e.to_string())?;
        let bus = pipeline.bus().ok_or("no bus")?;
        loop {
            let left = CHECK_LIMIT.saturating_sub(started.elapsed());
            if left.is_zero() {
                return Err("no key frame within 1 s".to_string());
            }
            if receiver.try_recv().is_ok() {
                return Ok(());
            }
            let wait = left.min(Duration::from_millis(10));
            if let Some(message) = bus.timed_pop_filtered(
                gst::ClockTime::from_nseconds(wait.as_nanos() as u64),
                &[gst::MessageType::Error, gst::MessageType::Eos],
            ) {
                if let gst::MessageView::Error(e) = message.view() {
                    return Err(e.error().to_string());
                }
                // EOS: every frame came out; the key frame was sent before it.
                return receiver.try_recv().map_err(|_| "no key frame".to_string());
            }
        }
    })();
    let vendor = vendor_by_name(element).or_else(|| adapter_vendor(&encoder, preferred));
    let _ = pipeline.set_state(gst::State::Null);
    result?;
    vendor.ok_or_else(|| "unknown vendor".to_string())
}

/// Variable bitrate with `bitrate_kbps` as the target and a 1.5× maximum, a key frame every `fps`
/// frames (1 s), no B-frames, and each encoder's quality preset (research R4 "Common settings").
/// NVENC also spends its bits where the eye sees them: spatial and temporal adaptive
/// quantization, as OBS's default tuning (hardening FR-016, research R14; at 2160p60 still far
/// above real time, the size within 4% of the target).
pub fn configure(encoder: &gst::Element, bitrate_kbps: u32, fps: u32) {
    configure_with_gop(encoder, bitrate_kbps, fps.max(1));
    let name = encoder.factory().map(|f| f.name().to_string()).unwrap_or_default();
    if name.starts_with("nv") {
        set_option(encoder, "spatial-aq", "true");
        set_option(encoder, "temporal-aq", "true");
    }
}

/// Each live encoder's low-delay switch (live research R3), set over [`configure`]'s settings.
/// `vah264enc`'s `b-frames=0` is already among them; `d3d12h264enc` and `openh264enc` have none.
const LIVE_SWITCHES: &[(&str, &[(&str, &str)])] = &[
    ("nvh264enc", &[("zerolatency", "true"), ("rc-lookahead", "0")]),
    // Required, not a preference: without it the iGPU does not keep 1080p60 in real time.
    ("amfh264enc", &[("usage", "ultra-low-latency")]),
    ("qsvh264enc", &[("low-latency", "true")]),
    ("vah264enc", &[("b-frames", "0")]),
    ("x264enc", &[("tune", "zerolatency")]),
];

/// [`configure`] for a live (live research R3): the same rate control and no B-frames, a GOP of
/// 2 s, and each encoder's low-delay switch. The key frame every second comes from `isofmp4mux`,
/// which asks for one at each fragment start; the encoder's own GOP is only a fallback, at 2 s
/// so it never lands one frame before a request (x264 on Linux did with 1 s, probe P2b).
pub fn configure_live(encoder: &gst::Element, bitrate_kbps: u32, fps: u32) {
    configure_with_gop(encoder, bitrate_kbps, fps.max(1).saturating_mul(2));
    let name = encoder.factory().map(|f| f.name().to_string()).unwrap_or_default();
    let switches = LIVE_SWITCHES.iter().find(|(element, _)| *element == name);
    for (property, value) in switches.map_or(&[][..], |(_, list)| list) {
        set_option(encoder, property, value);
    }
    // A bounded frame size (live research R3, T087): a VBV of an eighth of a second of the
    // maximum rate, so a key frame does not hold a chunk back on an upload at the live's rate.
    let maximum = bitrate_kbps.max(1).saturating_mul(3) / 2;
    let vbv = live_vbv_kbits(bitrate_kbps);
    if name.starts_with("nv") {
        set_option(encoder, "vbv-buffer-size", &vbv.to_string());
    } else if name == "x264enc" {
        set_option(
            encoder,
            "option-string",
            &format!("vbv-maxrate={maximum}:vbv-bufsize={vbv}"),
        );
    }
}

/// The live's VBV in kbits: an eighth of a second of the maximum rate (1.5× the target).
fn live_vbv_kbits(bitrate_kbps: u32) -> u32 {
    (bitrate_kbps.max(1).saturating_mul(3) / 2 / 8).max(1)
}

/// The live's encoder: [`order`]'s H.264 entry (live FR-011, H.264 only).
pub fn live_encoder(validated: &[Encoder], preferred: Option<Vendor>) -> Option<Encoder> {
    order(validated, preferred).into_iter().find(|e| e.codec == Codec::H264)
}

/// [`configure`] with a key frame every `gop` frames.
fn configure_with_gop(encoder: &gst::Element, bitrate_kbps: u32, gop: u32) {
    let name = encoder.factory().map(|f| f.name().to_string()).unwrap_or_default();
    // B-frames shift the picture by their composition offset: `mp4mux` writes no edit list in a
    // fragmented file to cancel it (task T032a). Set even where 0 is the default: x264's presets
    // turn them on (3 in `veryfast`).
    for name in ["bframes", "b-frames"] {
        if encoder.has_property(name) {
            set_option(encoder, name, "0");
        }
    }
    let target = bitrate_kbps.max(1);
    let maximum = target.saturating_mul(3) / 2;
    let gop = gop.to_string();
    if name == "x264enc" {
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
    } else if name == "openh264enc" {
        set_option(encoder, "rate-control", "bitrate");
        set_option(encoder, "bitrate", &(u64::from(target) * 1000).to_string());
        set_option(encoder, "max-bitrate", &(u64::from(maximum) * 1000).to_string());
        set_option(encoder, "gop-size", &gop);
    } else if name.starts_with("va") {
        // VA's `bitrate` is the maximum in VBR; the target is a percentage of it.
        set_option(encoder, "rate-control", "vbr");
        set_option(encoder, "bitrate", &maximum.to_string());
        set_option(encoder, "target-percentage", "67");
        set_option(encoder, "key-int-max", &gop);
    } else {
        let rate_control = if name.starts_with("nv") {
            "rc-mode"
        } else {
            "rate-control"
        };
        set_option(encoder, rate_control, "vbr");
        set_option(encoder, "bitrate", &target.to_string());
        set_option(encoder, "max-bitrate", &maximum.to_string());
        set_option(encoder, "gop-size", &gop);
        if name.starts_with("nv") {
            set_option(encoder, "preset", "p5");
        } else if name.starts_with("amf") {
            set_option(encoder, "preset", "quality");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoder(codec: Codec, element: &'static str, vendor: Vendor) -> Encoder {
        Encoder { codec, element, vendor }
    }

    fn software() -> Encoder {
        encoder(Codec::H264, "x264enc", Vendor::Software)
    }

    #[test]
    fn vendors_by_name() {
        assert_eq!(vendor_by_name("nvh264enc"), Some(Vendor::Nvidia));
        assert_eq!(vendor_by_name("amfav1enc"), Some(Vendor::Amd));
        assert_eq!(vendor_by_name("qsvh265enc"), Some(Vendor::Intel));
        assert_eq!(vendor_by_name("x264enc"), Some(Vendor::Software));
        assert_eq!(vendor_by_name("openh264enc"), Some(Vendor::Software));
        assert_eq!(vendor_by_name("d3d12h264enc"), None);
        assert_eq!(vendor_by_name("vah264enc"), None);
        assert_eq!(Vendor::from_pci_id(4318), Some(Vendor::Nvidia));
        assert_eq!(Vendor::from_pci_id(0x1002), Some(Vendor::Amd));
        assert_eq!(Vendor::from_pci_id(0x8086), Some(Vendor::Intel));
        assert_eq!(Vendor::from_pci_id(0x1414), None);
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
            table.iter().map(|e| e.element).collect::<Vec<_>>(),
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
            table.iter().map(|e| (e.codec, e.element)).collect::<Vec<_>>(),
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
            table.iter().map(|e| e.element).collect::<Vec<_>>(),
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
            table.iter().map(|e| e.element).collect::<Vec<_>>(),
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

    /// Every switch of [`LIVE_SWITCHES`] exists on its element and takes its value, and the GOP is
    /// 2 s, on the encoders registered here (the others are skipped).
    #[test]
    fn live_settings_exist_on_each_registered_element() {
        if gst::init().is_err() {
            return;
        }
        load_media_foundation();
        for (name, switches) in LIVE_SWITCHES {
            if gst::ElementFactory::find(name).is_none() {
                println!("{name} not registered: skipped");
                continue;
            }
            let element = gst::ElementFactory::make(name).build().unwrap();
            configure_live(&element, 6000, 60);
            for (property, value) in *switches {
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
        // The live's VBV: an eighth of a second of the 9000 kb/s maximum.
        assert_eq!(
            x264.property::<String>("option-string"),
            "vbv-maxrate=9000:vbv-bufsize=1125"
        );
    }

    #[test]
    fn the_live_bounds_nvencs_frame_size_and_the_recording_does_not() {
        if gst::init().is_err() || gst::ElementFactory::find("nvh264enc").is_none() {
            return;
        }
        let live = gst::ElementFactory::make("nvh264enc").build().unwrap();
        configure_live(&live, 8000, 60);
        assert_eq!(live.property::<u32>("vbv-buffer-size"), 1500);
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
        assert_eq!(live_vbv_kbits(8000), 1500);
        assert_eq!(live_vbv_kbits(6000), 1125);
        assert_eq!(live_vbv_kbits(0), 1);
    }

    #[test]
    fn software_h264_passes_its_check() {
        if gst::init().is_err() {
            return;
        }
        // A probe in a parallel test may be loading the plugin, which holds element creation
        // for about 1 s: wait for it outside the check's limit, as the probe does.
        load_media_foundation();
        for element in ["x264enc", "openh264enc"] {
            if gst::ElementFactory::find(element).is_some() {
                assert_eq!(check(element, None), Ok(Vendor::Software), "{element}");
            }
        }
    }

    /// This computer's table, printed (`cargo test -p capturax-record -- --ignored --nocapture`).
    #[test]
    #[ignore = "probes the real encoders"]
    fn probe_this_computer() {
        let (sender, receiver) = mpsc::channel();
        let started = Instant::now();
        probe_encoders(Some(Vendor::Nvidia), move |validated| {
            let _ = sender.send(validated);
        });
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
        let validated = validate_all(Some(Vendor::Nvidia), false);
        let nvenc: Vec<_> = validated.iter().filter(|e| e.element.starts_with("nv")).collect();
        assert!(!nvenc.is_empty(), "no NVENC validated: {validated:?}");
        let _source = gst::ElementFactory::make("mfvideosrc").build().unwrap();
        for e in nvenc {
            assert_eq!(check(e.element, None), Ok(Vendor::Nvidia), "{}", e.element);
        }
    }
}
