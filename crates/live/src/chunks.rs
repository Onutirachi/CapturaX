//! The muxer's fragmented MP4 regrouped for the viewers (research R4): the init segment once, then
//! one chunk per `moof` + `mdat`, flagged key when its video starts with a sync sample. Pure: the
//! bytes come in any cut (the pipeline's buffers), whole pieces go out.

use std::collections::VecDeque;
use std::sync::Arc;

/// Bytes shared by every viewer without copying.
pub type Bytes = Arc<[u8]>;

/// What became complete in the muxer's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// `ftyp` + `moov`: what a player needs before any chunk.
    Init {
        bytes: Bytes,
        /// The page's codec string: `avc1.PPCCLL` from `avcC`, then `mp4a.40.2` when there is
        /// an audio track (`avc1.64001f,mp4a.40.2`).
        codecs: String,
        /// The video track's timescale: [`Chunk::time`] and [`Chunk::duration`] count in it.
        timescale: u32,
    },
    Chunk(Chunk),
}

/// One `moof` + `mdat`, with any `styp` or `prft` before them (about 100 ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub bytes: Bytes,
    /// The video's first sample is a sync sample: a viewer may start here.
    pub key: bool,
    /// The video `tfdt`, in the video timescale.
    pub time: u64,
    /// The video samples' total duration, in the video timescale.
    pub duration: u64,
}

/// A track's defaults from its `trex`.
#[derive(Debug, Clone, Copy, Default)]
struct TrackDefaults {
    duration: u32,
    flags: u32,
}

/// What the init segment says about the video track.
#[derive(Debug, Clone, Default)]
struct VideoTrack {
    id: u32,
    defaults: TrackDefaults,
}

/// The `sample_is_non_sync_sample` bit of the sample flags (ISO/IEC 14496-12).
const NON_SYNC: u32 = 0x0001_0000;

/// Splits the muxer's bytes into [`Piece`]s (research R4).
#[derive(Debug, Default)]
pub struct Chunker {
    /// Bytes of the box not complete yet.
    pending: Vec<u8>,
    /// `ftyp` waiting for its `moov`.
    ftyp: Vec<u8>,
    /// `styp`, `prft` and the `moof` waiting for their `mdat`.
    head: Vec<u8>,
    /// Where the `moof` starts in `head`, once it came.
    moof_at: Option<usize>,
    /// The video track, once an init segment named one.
    video: Option<VideoTrack>,
    /// Where the last chunk's video ended: the time of a chunk without video.
    next_time: u64,
}

impl Chunker {
    pub fn new() -> Chunker {
        Chunker::default()
    }

    /// Returns what became complete: the init segment once, then chunks.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Piece> {
        let mut pending = std::mem::take(&mut self.pending);
        pending.extend_from_slice(bytes);
        let mut pieces = Vec::new();
        let mut start = 0;
        while let Some(header) = box_header(&pending[start..]) {
            let Some(size) = header.size else {
                log::error!(
                    "live stream: a box of size {} cannot be read; bytes dropped",
                    header.raw
                );
                start = pending.len();
                break;
            };
            if pending.len() - start < size {
                break;
            }
            let end = start + size;
            if let Some(piece) = self.take(header.kind, &pending[start..end]) {
                pieces.push(piece);
            }
            start = end;
        }
        pending.drain(..start);
        self.pending = pending;
        pieces
    }

    /// One whole top-level box.
    fn take(&mut self, kind: [u8; 4], whole: &[u8]) -> Option<Piece> {
        match &kind {
            b"ftyp" => {
                self.ftyp = whole.to_vec();
                None
            }
            b"moov" => {
                let piece = self.init(whole);
                self.ftyp.clear();
                piece
            }
            b"styp" | b"prft" if self.moof_at.is_none() => {
                self.head.extend_from_slice(whole);
                None
            }
            b"moof" => {
                if self.moof_at.is_some() {
                    log::warn!("live stream: a moof without its mdat; dropped");
                    self.head.clear();
                }
                self.moof_at = Some(self.head.len());
                self.head.extend_from_slice(whole);
                None
            }
            b"mdat" => {
                let Some(at) = self.moof_at.take() else {
                    log::warn!("live stream: an mdat without a moof; dropped");
                    self.head.clear();
                    return None;
                };
                let moof = &self.head[at..];
                let next_time = self.next_time;
                let chunk = self
                    .video
                    .as_ref()
                    .map(|video| read_moof(moof, video).unwrap_or((false, next_time, 0)));
                let mut bytes = std::mem::take(&mut self.head);
                bytes.extend_from_slice(whole);
                match chunk {
                    Some((key, time, duration)) => {
                        self.next_time = time + duration;
                        Some(Piece::Chunk(Chunk {
                            bytes: bytes.into(),
                            key,
                            time,
                            duration,
                        }))
                    }
                    None => {
                        log::warn!("live stream: a chunk before the init segment; dropped");
                        None
                    }
                }
            }
            _ => None,
        }
    }

    /// The init segment from `ftyp` (if any came) and `moov`.
    fn init(&mut self, moov: &[u8]) -> Option<Piece> {
        let Some(info) = read_moov(moov) else {
            log::error!("live stream: the moov has no video track; ignored");
            return None;
        };
        self.video = Some(info.video);
        let mut bytes = std::mem::take(&mut self.ftyp);
        bytes.extend_from_slice(moov);
        Some(Piece::Init {
            bytes: bytes.into(),
            codecs: info.codecs,
            timescale: info.timescale,
        })
    }
}

/// The chunks since the last key chunk (research R4): what a new viewer gets after the init
/// segment.
#[derive(Debug)]
pub struct KeyWindow {
    chunks: VecDeque<Chunk>,
    /// The longest window, in the video timescale (2 s).
    limit: u64,
    /// The window grew past the limit since the last key chunk (logged once).
    faulted: bool,
}

/// The longest window: with a key frame every second, more is an encoder fault.
const KEY_WINDOW_SECONDS: u64 = 2;

impl KeyWindow {
    pub fn new(timescale: u32) -> KeyWindow {
        KeyWindow {
            chunks: VecDeque::new(),
            limit: u64::from(timescale.max(1)) * KEY_WINDOW_SECONDS,
            faulted: false,
        }
    }

    /// A key chunk starts a new window; any other joins the current one. Chunks before the first
    /// key chunk are not kept (no viewer can start on them). A window longer than 2 s is an
    /// encoder fault: logged, and its oldest chunks dropped.
    pub fn push(&mut self, chunk: &Chunk) {
        if chunk.key {
            self.chunks.clear();
            self.faulted = false;
        } else if self.chunks.is_empty() && !self.faulted {
            return;
        }
        self.chunks.push_back(chunk.clone());
        while self.span() > self.limit && self.chunks.len() > 1 {
            if !self.faulted {
                log::error!("live stream: no key frame for over {KEY_WINDOW_SECONDS} s; the encoder is faulty");
                self.faulted = true;
            }
            self.chunks.pop_front();
        }
    }

    /// The window's chunks, oldest first.
    pub fn chunks(&self) -> impl Iterator<Item = &Chunk> {
        self.chunks.iter()
    }

    /// Whether the window starts on a key chunk.
    pub fn starts_with_key(&self) -> bool {
        self.chunks.front().is_some_and(|c| c.key)
    }

    /// From the first chunk's start to the last one's end.
    fn span(&self) -> u64 {
        match (self.chunks.front(), self.chunks.back()) {
            (Some(first), Some(last)) => (last.time + last.duration).saturating_sub(first.time),
            _ => 0,
        }
    }
}

/// A box header: its type and size. `size` is none for a size that cannot be used (0, "to the
/// end of the file", or smaller than the header).
struct BoxHeader {
    kind: [u8; 4],
    size: Option<usize>,
    raw: u64,
    head: usize,
}

/// The header at the start of `bytes`, if all of it is there.
fn box_header(bytes: &[u8]) -> Option<BoxHeader> {
    if bytes.len() < 8 {
        return None;
    }
    let kind = [bytes[4], bytes[5], bytes[6], bytes[7]];
    let (raw, head) = match be32(bytes, 0)? {
        1 => (be64(bytes, 8)?, 16),
        size => (u64::from(size), 8),
    };
    let size = usize::try_from(raw).ok().filter(|s| *s >= head);
    Some(BoxHeader { kind, size, raw, head })
}

/// The child boxes in `bytes` as (type, body), stopping at the first box that does not fit.
fn children(bytes: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let header = box_header(rest)?;
        let size = header.size.filter(|s| *s <= rest.len())?;
        let body = &rest[header.head..size];
        rest = &rest[size..];
        Some((header.kind, body))
    })
}

/// The first child of type `kind`.
fn child<'a>(bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    children(bytes).find(|(k, _)| k == kind).map(|(_, body)| body)
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn be64(bytes: &[u8], at: usize) -> Option<u64> {
    let b = bytes.get(at..at + 8)?;
    Some(u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

/// What the init segment gives the chunker and the page.
struct MoovInfo {
    video: VideoTrack,
    timescale: u32,
    codecs: String,
}

/// The video track (its id, timescale and `avcC` profile), whether an audio track is there, and
/// the `trex` defaults, from a whole `moov` box.
fn read_moov(moov: &[u8]) -> Option<MoovInfo> {
    let body = &moov[box_header(moov)?.head..];
    let mut video: Option<(u32, u32, String)> = None;
    let mut audio = false;
    for (_, trak) in children(body).filter(|(k, _)| k == b"trak") {
        let Some(mdia) = child(trak, b"mdia") else { continue };
        let handler = child(mdia, b"hdlr").and_then(|h| h.get(8..12));
        match handler {
            Some(b"vide") if video.is_none() => {
                let id = child(trak, b"tkhd").and_then(|tkhd| {
                    let version = *tkhd.first()?;
                    be32(tkhd, if version == 1 { 20 } else { 12 })
                });
                let timescale = child(mdia, b"mdhd").and_then(|mdhd| {
                    let version = *mdhd.first()?;
                    be32(mdhd, if version == 1 { 20 } else { 12 })
                });
                if let (Some(id), Some(timescale)) = (id, timescale) {
                    video = Some((id, timescale, avc_codec(mdia).unwrap_or_else(|| "avc1".into())));
                }
            }
            Some(b"soun") => audio = true,
            _ => {}
        }
    }
    let (id, timescale, mut codecs) = video?;
    if audio {
        codecs.push_str(",mp4a.40.2");
    }
    let defaults = child(body, b"mvex")
        .into_iter()
        .flat_map(|mvex| children(mvex).filter(|(k, _)| k == b"trex"))
        .find(|(_, trex)| be32(trex, 4) == Some(id))
        .map(|(_, trex)| TrackDefaults {
            duration: be32(trex, 12).unwrap_or(0),
            flags: be32(trex, 20).unwrap_or(0),
        })
        .unwrap_or_default();
    Some(MoovInfo {
        video: VideoTrack { id, defaults },
        timescale,
        codecs,
    })
}

/// `avc1.PPCCLL` from the `avcC` of the video's sample entry.
fn avc_codec(mdia: &[u8]) -> Option<String> {
    let stsd = child(child(child(mdia, b"minf")?, b"stbl")?, b"stsd")?;
    // version and flags, entry count, then the entries.
    let (kind, entry) = children(stsd.get(8..)?).next()?;
    if !matches!(&kind, b"avc1" | b"avc3") {
        return None;
    }
    // A visual sample entry's fields take 78 bytes before its child boxes.
    let avcc = child(entry.get(78..)?, b"avcC")?;
    let p = avcc.get(1..4)?;
    Some(format!(
        "{}.{:02x}{:02x}{:02x}",
        String::from_utf8_lossy(&kind),
        p[0],
        p[1],
        p[2]
    ))
}

/// The video `traf`'s first-sample sync flag, `tfdt` and total sample duration in a whole `moof`.
/// None for a `moof` without the video track.
fn read_moof(moof: &[u8], video: &VideoTrack) -> Option<(bool, u64, u64)> {
    let header = box_header(moof)?;
    for (_, traf) in children(&moof[header.head..]).filter(|(k, _)| k == b"traf") {
        let Some(tfhd) = child(traf, b"tfhd") else { continue };
        if be32(tfhd, 4) != Some(video.id) {
            continue;
        }
        let mut defaults = video.defaults;
        let tf_flags = be32(tfhd, 0).unwrap_or(0) & 0x00ff_ffff;
        let mut at = 8;
        for (bit, len) in [(0x01, 8), (0x02, 4)] {
            if tf_flags & bit != 0 {
                at += len;
            }
        }
        if tf_flags & 0x08 != 0 {
            defaults.duration = be32(tfhd, at).unwrap_or(defaults.duration);
            at += 4;
        }
        if tf_flags & 0x10 != 0 {
            at += 4;
        }
        if tf_flags & 0x20 != 0 {
            defaults.flags = be32(tfhd, at).unwrap_or(defaults.flags);
        }
        let time = child(traf, b"tfdt")
            .and_then(|tfdt| match tfdt.first()? {
                1 => be64(tfdt, 4),
                _ => be32(tfdt, 4).map(u64::from),
            })
            .unwrap_or(0);
        let (first_flags, duration) =
            children(traf)
                .filter(|(k, _)| k == b"trun")
                .fold((None, 0), |(first, total), (_, trun)| {
                    let (flags, duration) = read_trun(trun, defaults);
                    (first.or(flags), total + duration)
                });
        let key = first_flags.unwrap_or(defaults.flags) & NON_SYNC == 0;
        return Some((key, time, duration));
    }
    None
}

/// A `trun`'s first sample flags (none when it has no sample) and its samples' total duration.
fn read_trun(trun: &[u8], defaults: TrackDefaults) -> (Option<u32>, u64) {
    let flags = be32(trun, 0).unwrap_or(0) & 0x00ff_ffff;
    let count = be32(trun, 4).unwrap_or(0);
    let mut at = 8;
    if flags & 0x01 != 0 {
        at += 4;
    }
    let first_sample_flags = (flags & 0x04 != 0).then(|| be32(trun, at)).flatten();
    if flags & 0x04 != 0 {
        at += 4;
    }
    let per_sample = [0x100, 0x200, 0x400, 0x800]
        .iter()
        .filter(|bit| flags & **bit != 0)
        .count()
        * 4;
    let mut first = first_sample_flags;
    let mut total = 0u64;
    for n in 0..count as usize {
        let sample = at + n * per_sample;
        let mut field = sample;
        let duration = if flags & 0x100 != 0 {
            let d = be32(trun, field);
            field += 4;
            d
        } else {
            Some(defaults.duration)
        };
        let Some(duration) = duration else { break };
        total += u64::from(duration);
        if flags & 0x200 != 0 {
            field += 4;
        }
        if n == 0 && first.is_none() {
            first = if flags & 0x400 != 0 {
                be32(trun, field)
            } else {
                Some(defaults.flags)
            };
        }
    }
    (first, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of `kind` around `body`.
    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(body);
        b
    }

    /// A box with a 64-bit size.
    fn large_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut b = 1u32.to_be_bytes().to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(&((body.len() + 16) as u64).to_be_bytes());
        b.extend_from_slice(body);
        b
    }

    fn full(version: u8, flags: u32, rest: &[u8]) -> Vec<u8> {
        let mut b = ((u32::from(version) << 24) | flags).to_be_bytes().to_vec();
        b.extend_from_slice(rest);
        b
    }

    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    /// A minimal `moov`: a video track 1 (timescale 90 000, High 3.1) and, when asked, an audio
    /// track 2 and `trex` boxes with these default sample flags.
    fn moov(audio: bool, trex_flags: Option<u32>) -> Vec<u8> {
        let trak = |id: u32, handler: &[u8; 4], timescale: u32, entry: Vec<u8>| {
            let tkhd = mp4_box(b"tkhd", &full(0, 3, &words(&[0, 0, id, 0, 0])));
            let mdhd = mp4_box(b"mdhd", &full(0, 0, &words(&[0, 0, timescale, 0, 0])));
            let mut hdlr_body = full(0, 0, &[0; 4]);
            hdlr_body.extend_from_slice(handler);
            hdlr_body.extend_from_slice(&[0; 13]);
            let hdlr = mp4_box(b"hdlr", &hdlr_body);
            let mut stsd_body = full(0, 0, &words(&[1]));
            stsd_body.extend_from_slice(&entry);
            let stbl = mp4_box(b"stbl", &mp4_box(b"stsd", &stsd_body));
            let minf = mp4_box(b"minf", &stbl);
            let mdia = mp4_box(b"mdia", &[mdhd, hdlr, minf].concat());
            mp4_box(b"trak", &[tkhd, mdia].concat())
        };
        let mut avc1 = vec![0u8; 78];
        avc1.extend_from_slice(&mp4_box(b"avcC", &[1, 0x64, 0x00, 0x1f, 0xff]));
        let mut body = mp4_box(b"mvhd", &full(0, 0, &[0; 96]));
        body.extend_from_slice(&trak(1, b"vide", 90_000, mp4_box(b"avc1", &avc1)));
        if audio {
            body.extend_from_slice(&trak(2, b"soun", 48_000, mp4_box(b"mp4a", &[0; 28])));
        }
        if let Some(flags) = trex_flags {
            let trex = |id: u32| mp4_box(b"trex", &full(0, 0, &words(&[id, 1, 3000, 0, flags])));
            body.extend_from_slice(&mp4_box(b"mvex", &[trex(2), trex(1)].concat()));
        }
        mp4_box(b"moov", &body)
    }

    /// A `moof` + `mdat` for track 1 at `time`: `count` samples of 3000 ticks, the flags placed
    /// as asked.
    fn chunk(
        time: u64,
        count: u32,
        tfhd_flags: Option<u32>,
        first_flags: Option<u32>,
        sample_flags: Option<u32>,
    ) -> Vec<u8> {
        let mut tfhd_rest = words(&[1]);
        let mut tf = 0;
        if let Some(f) = tfhd_flags {
            tf |= 0x20;
            tfhd_rest.extend_from_slice(&words(&[f]));
        }
        let tfhd = mp4_box(b"tfhd", &full(0, tf, &tfhd_rest));
        let tfdt = mp4_box(b"tfdt", &full(1, 0, &time.to_be_bytes()));
        let mut tr = 0x01 | 0x100 | 0x200;
        let mut trun_rest = words(&[count, 0]);
        if let Some(f) = first_flags {
            tr |= 0x04;
            trun_rest.extend_from_slice(&words(&[f]));
        }
        if sample_flags.is_some() {
            tr |= 0x400;
        }
        for _ in 0..count {
            trun_rest.extend_from_slice(&words(&[3000, 10]));
            if let Some(f) = sample_flags {
                trun_rest.extend_from_slice(&words(&[f]));
            }
        }
        let trun = mp4_box(b"trun", &full(0, tr, &trun_rest));
        let traf = mp4_box(b"traf", &[tfhd, tfdt, trun].concat());
        let moof = mp4_box(b"moof", &[mp4_box(b"mfhd", &full(0, 0, &words(&[1]))), traf].concat());
        [moof, mp4_box(b"mdat", &vec![0xAB; count as usize * 10])].concat()
    }

    const SYNC: u32 = 0x0200_0000;
    const NOT_SYNC: u32 = 0x0101_0000;

    fn chunks(pieces: &[Piece]) -> Vec<&Chunk> {
        pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Chunk(c) => Some(c),
                Piece::Init { .. } => None,
            })
            .collect()
    }

    #[test]
    fn init_segment_codecs_and_timescale() {
        let ftyp = mp4_box(b"ftyp", b"iso6\0\0\0\0iso6");
        let moov = moov(true, Some(NOT_SYNC));
        let mut c = Chunker::new();
        let pieces = c.push(&[ftyp.clone(), moov.clone()].concat());
        assert_eq!(
            pieces,
            [Piece::Init {
                bytes: [ftyp, moov].concat().into(),
                codecs: "avc1.64001f,mp4a.40.2".into(),
                timescale: 90_000
            }]
        );
        // Without audio: the video's codec only.
        let pieces = Chunker::new().push(&moov_only(false));
        assert!(matches!(&pieces[..], [Piece::Init { codecs, .. }] if codecs == "avc1.64001f"));
    }

    fn moov_only(audio: bool) -> Vec<u8> {
        moov(audio, Some(0))
    }

    #[test]
    fn key_flags_in_their_order_of_precedence() {
        let mut c = Chunker::new();
        c.push(&moov(false, Some(NOT_SYNC)));
        let cases = [
            // trun's first-sample flags win over the sample flags and tfhd's.
            (chunk(0, 3, Some(NOT_SYNC), Some(SYNC), Some(NOT_SYNC)), true),
            (chunk(0, 3, Some(SYNC), Some(NOT_SYNC), Some(SYNC)), false),
            // Then the first sample's own flags.
            (chunk(0, 3, Some(NOT_SYNC), None, Some(SYNC)), true),
            (chunk(0, 3, Some(SYNC), None, Some(NOT_SYNC)), false),
            // Then tfhd's default flags.
            (chunk(0, 3, Some(SYNC), None, None), true),
            (chunk(0, 3, Some(NOT_SYNC), None, None), false),
            // Then trex's (not sync here).
            (chunk(0, 3, None, None, None), false),
        ];
        for (n, (bytes, key)) in cases.into_iter().enumerate() {
            let pieces = c.push(&bytes);
            assert_eq!(chunks(&pieces).len(), 1, "case {n}");
            assert_eq!(chunks(&pieces)[0].key, key, "case {n}");
        }
        // trex's flags sync: key.
        let mut c = Chunker::new();
        c.push(&moov(false, Some(SYNC)));
        assert!(chunks(&c.push(&chunk(0, 3, None, None, None)))[0].key);
    }

    #[test]
    fn missing_trex_falls_back_to_the_fragment_flags() {
        let mut c = Chunker::new();
        assert_eq!(c.push(&moov(true, None)).len(), 1);
        assert!(chunks(&c.push(&chunk(0, 3, None, Some(SYNC), None)))[0].key);
        assert!(!chunks(&c.push(&chunk(9000, 3, Some(NOT_SYNC), None, None)))[0].key);
        // No flag anywhere: read as sync (no trex says otherwise).
        assert!(chunks(&c.push(&chunk(18_000, 3, None, None, None)))[0].key);
    }

    #[test]
    fn time_duration_and_the_head_boxes() {
        let mut c = Chunker::new();
        c.push(&moov(false, Some(NOT_SYNC)));
        let styp = mp4_box(b"styp", b"msdh\0\0\0\0msdh");
        let prft = mp4_box(b"prft", &full(1, 0, &[0; 20]));
        let body = chunk(5_000_000_000, 4, None, Some(SYNC), None);
        let pieces = c.push(&[styp.clone(), prft.clone(), body.clone()].concat());
        let got = chunks(&pieces);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].bytes[..], [styp, prft, body].concat()[..]);
        assert_eq!((got[0].time, got[0].duration), (5_000_000_000, 12_000));
        // A chunk without the video track (audio only): not key, at the last chunk's end.
        let audio = chunk(0, 2, None, Some(SYNC), None);
        let audio: Vec<u8> = {
            // Track 1 → 2 in its tfhd (the first traf's tfhd body starts after moof, mfhd, traf
            // headers and the tfhd header with its version and flags).
            let mut a = audio.clone();
            let at = 8 + 16 + 8 + 8 + 4;
            a[at..at + 4].copy_from_slice(&2u32.to_be_bytes());
            a
        };
        let got = c.push(&audio);
        assert_eq!(
            (chunks(&got)[0].key, chunks(&got)[0].time, chunks(&got)[0].duration),
            (false, 5_000_012_000, 0)
        );
        // A free box between chunks is ignored.
        let pieces = c.push(&[mp4_box(b"free", &[0; 4]), chunk(1, 2, None, None, None)].concat());
        assert_eq!(chunks(&pieces)[0].bytes.len(), chunk(1, 2, None, None, None).len());
    }

    #[test]
    fn a_64_bit_mdat_and_moof() {
        let mut c = Chunker::new();
        c.push(&moov(false, Some(NOT_SYNC)));
        let small = chunk(0, 2, None, Some(SYNC), None);
        // Rewrite both boxes with 64-bit sizes.
        let moof_size = u32::from_be_bytes(small[0..4].try_into().unwrap()) as usize;
        let (moof, mdat) = small.split_at(moof_size);
        let large = [large_box(b"moof", &moof[8..]), large_box(b"mdat", &mdat[8..])].concat();
        for cut in [1, 7, large.len()] {
            let mut c2 = Chunker::new();
            c2.push(&moov(false, Some(NOT_SYNC)));
            let got: Vec<Chunk> = large
                .chunks(cut)
                .flat_map(|part| c2.push(part))
                .filter_map(|p| match p {
                    Piece::Chunk(c) => Some(c),
                    Piece::Init { .. } => None,
                })
                .collect();
            assert_eq!(got.len(), 1, "cut {cut}");
            assert!(got[0].key);
            assert_eq!(got[0].bytes[..], large[..]);
            assert_eq!(got[0].duration, 6000);
        }
        assert_eq!(chunks(&c.push(&large)).len(), 1);
    }

    #[test]
    fn broken_boxes_are_dropped() {
        let mut c = Chunker::new();
        // A chunk before any init segment: nothing.
        assert!(c.push(&chunk(0, 1, None, Some(SYNC), None)).is_empty());
        c.push(&moov(false, Some(NOT_SYNC)));
        // An mdat alone: nothing; the next chunk still comes.
        assert!(c.push(&mp4_box(b"mdat", &[1, 2, 3])).is_empty());
        assert_eq!(chunks(&c.push(&chunk(0, 1, None, Some(SYNC), None))).len(), 1);
        // A size of 0 cannot be read: the bytes are dropped, later boxes read again.
        assert!(c.push(&[0, 0, 0, 0, b'm', b'd', b'a', b't', 9, 9]).is_empty());
        assert_eq!(chunks(&c.push(&chunk(0, 1, None, Some(SYNC), None))).len(), 1);
    }

    /// 10 s of `isofmp4mux` output (x264 at 30 fps with a key frame every second, AAC).
    const STREAM: &[u8] = include_bytes!("../tests/data/stream-x264.mp4");

    fn split(cut: usize) -> Vec<Piece> {
        let mut c = Chunker::new();
        STREAM.chunks(cut).flat_map(|part| c.push(part)).collect()
    }

    #[test]
    fn recorded_stream_in_any_cut() {
        let whole = split(STREAM.len());
        let Piece::Init {
            bytes,
            codecs,
            timescale,
        } = &whole[0]
        else {
            panic!("the first piece is the init segment");
        };
        assert!(
            codecs.starts_with("avc1.") && codecs.ends_with(",mp4a.40.2"),
            "{codecs}"
        );
        assert_eq!(codecs.len(), "avc1.PPCCLL,mp4a.40.2".len());
        assert!(*timescale > 0);
        assert_eq!(&bytes[4..8], b"ftyp");
        let got = chunks(&whole);
        // About 100 ms each over 10 s.
        assert!((90..=110).contains(&got.len()), "{} chunks", got.len());
        // Every byte is in a piece, in order.
        let mut joined = bytes.to_vec();
        for c in &got {
            joined.extend_from_slice(&c.bytes);
        }
        assert_eq!(joined, STREAM);
        // A key chunk every second, the first one key; times follow one another.
        assert!(got[0].key);
        let keys: Vec<u64> = got.iter().filter(|c| c.key).map(|c| c.time).collect();
        assert!((9..=11).contains(&keys.len()), "{keys:?}");
        let second = u64::from(*timescale);
        assert!(keys.windows(2).all(|w| w[1] - w[0] <= second), "{keys:?}");
        for pair in got.windows(2) {
            assert_eq!(pair[0].time + pair[0].duration, pair[1].time);
        }
        // Cut in 1 and 7 bytes: the same pieces.
        assert_eq!(split(1), whole);
        assert_eq!(split(7), whole);
    }

    #[test]
    fn recorded_stream_through_the_key_window() {
        let pieces = split(4096);
        let Piece::Init { timescale, .. } = &pieces[0] else {
            panic!()
        };
        let mut w = KeyWindow::new(*timescale);
        for c in chunks(&pieces) {
            w.push(c);
            assert!(w.starts_with_key());
            assert!(w.chunks().count() <= 12);
        }
    }

    fn piece(key: bool, time: u64) -> Chunk {
        Chunk {
            bytes: Arc::from(&[0u8][..]),
            key,
            time,
            duration: 9000,
        }
    }

    #[test]
    fn key_window_keeps_the_chunks_since_the_last_key() {
        let mut w = KeyWindow::new(90_000);
        // Before any key chunk: nothing kept.
        w.push(&piece(false, 0));
        assert_eq!(w.chunks().count(), 0);
        w.push(&piece(true, 9000));
        w.push(&piece(false, 18_000));
        w.push(&piece(false, 27_000));
        assert_eq!(w.chunks().map(|c| c.time).collect::<Vec<_>>(), [9000, 18_000, 27_000]);
        assert!(w.starts_with_key());
        w.push(&piece(true, 36_000));
        assert_eq!(w.chunks().map(|c| c.time).collect::<Vec<_>>(), [36_000]);
    }

    #[test]
    fn key_window_over_two_seconds_is_trimmed() {
        let mut w = KeyWindow::new(90_000);
        w.push(&piece(true, 0));
        // 20 chunks of 0.1 s: exactly 2 s, kept whole.
        for n in 1..20 {
            w.push(&piece(false, n * 9000));
        }
        assert_eq!(w.chunks().count(), 20);
        assert!(w.starts_with_key());
        // One more: 2.1 s, the oldest goes.
        w.push(&piece(false, 20 * 9000));
        assert_eq!(w.chunks().count(), 20);
        assert!(!w.starts_with_key());
        assert_eq!(w.chunks().next().unwrap().time, 9000);
        for n in 21..40 {
            w.push(&piece(false, n * 9000));
        }
        assert_eq!(w.chunks().count(), 20);
        // The next key chunk heals it.
        w.push(&piece(true, 40 * 9000));
        assert_eq!(w.chunks().count(), 1);
        assert!(w.starts_with_key());
    }
}
