//! The HLS fallback (research R5): segments cut from the chunker's chunks, key chunk to key chunk,
//! and a 5-segment sliding playlist. Pure: chunks come in, text and bytes go out; the routes and
//! their keys are the server's (contracts/http.md).

use std::collections::VecDeque;

use crate::chunks::{Bytes, Chunk};

/// Segments listed in the playlist.
const LISTED: usize = 5;
/// Segments kept for the players still fetching them (the playlist's and a few before).
const KEPT: usize = 8;
/// A segment longer than this has no key frame in sight: an encoder fault (the key window logs
/// it). It is dropped, so its memory stays bounded and the target duration stays put.
const MAX_SEGMENT_SECONDS: u64 = 10;

/// One finished segment.
#[derive(Debug)]
struct Segment {
    number: u64,
    bytes: Bytes,
    /// In milliseconds, rounded.
    duration_ms: u64,
    /// The first segment of a run after another run: `#EXT-X-DISCONTINUITY` before it.
    discontinuity: bool,
}

/// The segment being cut: the chunks since the last key chunk.
#[derive(Debug)]
struct Building {
    bytes: Vec<u8>,
    /// The first chunk's `tfdt`.
    time: u64,
    /// The last chunk's end.
    end: u64,
}

/// The fallback's segments and playlist (research R5).
#[derive(Debug)]
pub struct Hls {
    init: Bytes,
    timescale: u32,
    /// Finished segments, oldest first, at most [`KEPT`].
    segments: VecDeque<Segment>,
    building: Option<Building>,
    /// The next finished segment's number (its media sequence number).
    next_number: u64,
    /// The next finished segment starts a new run after an earlier one.
    discontinuity_next: bool,
    /// Segments with a discontinuity no longer in `segments` (`#EXT-X-DISCONTINUITY-SEQUENCE`
    /// counts them with those kept but no longer listed).
    discontinuities_gone: u64,
    /// `#EXT-X-TARGETDURATION`: the longest segment so far, in whole seconds (rounded), never
    /// lower than 1. It only grows, as RFC 8216 asks it not to change.
    target: u64,
}

impl Hls {
    /// A run's init segment and its video timescale ([`crate::chunks::Piece::Init`]).
    pub fn new(init: Bytes, timescale: u32) -> Hls {
        Hls {
            init,
            timescale: timescale.max(1),
            segments: VecDeque::new(),
            building: None,
            next_number: 0,
            discontinuity_next: false,
            discontinuities_gone: 0,
            target: 1,
        }
    }

    /// A new run (Apply): its init segment replaces the old one, the old run's segments are
    /// forgotten (they need the old init), the numbers go on and the new run's first segment is
    /// a discontinuity.
    pub fn reset(&mut self, init: Bytes, timescale: u32) {
        self.init = init;
        self.timescale = timescale.max(1);
        self.building = None;
        for segment in self.segments.drain(..) {
            if segment.discontinuity {
                self.discontinuities_gone += 1;
            }
        }
        self.discontinuity_next = self.next_number > 0;
    }

    /// A key chunk ends the segment being cut (its duration from the `tfdt` difference) and
    /// starts the next; any other joins it. Chunks before the run's first key chunk are dropped.
    pub fn push(&mut self, chunk: &Chunk) {
        if chunk.key {
            if let Some(building) = self.building.take() {
                let duration = if chunk.time > building.time {
                    chunk.time - building.time
                } else {
                    building.end.saturating_sub(building.time)
                };
                self.publish(building.bytes, duration);
            }
            self.building = Some(Building {
                bytes: chunk.bytes.to_vec(),
                time: chunk.time,
                end: chunk.time + chunk.duration,
            });
        } else if let Some(building) = &mut self.building {
            building.bytes.extend_from_slice(&chunk.bytes);
            building.end = chunk.time + chunk.duration;
            let limit = u64::from(self.timescale) * MAX_SEGMENT_SECONDS;
            if building.end.saturating_sub(building.time) > limit {
                log::warn!("live HLS: no key frame for over {MAX_SEGMENT_SECONDS} s; segment dropped");
                self.building = None;
            }
        }
    }

    /// The media playlist for a viewer: the last [`LISTED`] segments, every URI with its key.
    pub fn playlist(&self, key: &str) -> String {
        let listed_from = self.segments.len().saturating_sub(LISTED);
        let listed = self.segments.range(listed_from..);
        let sequence = self.segments.get(listed_from).map_or(self.next_number, |s| s.number);
        let discontinuity_sequence =
            self.discontinuities_gone + self.segments.range(..listed_from).filter(|s| s.discontinuity).count() as u64;
        let mut text = format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:{sequence}\n",
            self.target
        );
        if discontinuity_sequence > 0 {
            text.push_str(&format!("#EXT-X-DISCONTINUITY-SEQUENCE:{discontinuity_sequence}\n"));
        }
        text.push_str("#EXT-X-INDEPENDENT-SEGMENTS\n");
        text.push_str(&format!("#EXT-X-MAP:URI=\"init.mp4?k={key}\"\n"));
        for segment in listed {
            if segment.discontinuity {
                text.push_str("#EXT-X-DISCONTINUITY\n");
            }
            text.push_str(&format!(
                "#EXTINF:{}.{:03},\n{}.m4s?k={key}\n",
                segment.duration_ms / 1000,
                segment.duration_ms % 1000,
                segment.number
            ));
        }
        text
    }

    /// A kept segment's bytes; `None` for one not kept (or not finished yet): `404`.
    pub fn segment(&self, number: u64) -> Option<Bytes> {
        self.segments
            .iter()
            .find(|s| s.number == number)
            .map(|s| s.bytes.clone())
    }

    /// The current run's init segment (`/hls/init.mp4`).
    pub fn init(&self) -> Bytes {
        self.init.clone()
    }

    fn publish(&mut self, bytes: Vec<u8>, duration: u64) {
        let timescale = u64::from(self.timescale);
        let duration_ms = (duration * 1000 + timescale / 2) / timescale;
        self.target = self.target.max((duration_ms + 500) / 1000);
        self.segments.push_back(Segment {
            number: self.next_number,
            bytes: Bytes::from(bytes),
            duration_ms,
            discontinuity: std::mem::take(&mut self.discontinuity_next),
        });
        self.next_number += 1;
        while self.segments.len() > KEPT {
            if self.segments.pop_front().is_some_and(|s| s.discontinuity) {
                self.discontinuities_gone += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunks::{Chunker, Piece};
    use std::sync::Arc;

    const KEY: &str = "AAAAAAAAAAAAAAAAAAAAAA";

    /// A 0.1 s chunk at 90 kHz whose single byte tells it apart.
    fn chunk(key: bool, n: u64) -> Chunk {
        Chunk {
            bytes: Arc::from(&[n as u8][..]),
            key,
            time: n * 9000,
            duration: 9000,
        }
    }

    fn init(tag: u8) -> Bytes {
        Arc::from(&[tag][..])
    }

    /// Ten chunks per segment from chunk `from`: `count` segments finished, the next one started.
    fn feed(hls: &mut Hls, from: u64, count: u64) {
        for n in from..=from + count * 10 {
            hls.push(&chunk(n % 10 == 0, n));
        }
    }

    #[test]
    fn empty_playlist() {
        let hls = Hls::new(init(1), 90_000);
        assert_eq!(
            hls.playlist(KEY),
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n\
             #EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"init.mp4?k=AAAAAAAAAAAAAAAAAAAAAA\"\n"
        );
        assert_eq!(hls.segment(0), None);
        assert_eq!(&hls.init()[..], [1]);
    }

    #[test]
    fn segments_cut_key_to_key() {
        let mut hls = Hls::new(init(1), 90_000);
        // Before the first key chunk: dropped.
        hls.push(&chunk(false, 1));
        hls.push(&chunk(false, 2));
        feed(&mut hls, 10, 2);
        assert_eq!(
            hls.playlist(KEY),
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n\
             #EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"init.mp4?k=AAAAAAAAAAAAAAAAAAAAAA\"\n\
             #EXTINF:1.000,\n0.m4s?k=AAAAAAAAAAAAAAAAAAAAAA\n\
             #EXTINF:1.000,\n1.m4s?k=AAAAAAAAAAAAAAAAAAAAAA\n"
        );
        assert_eq!(&hls.segment(0).unwrap()[..], (10..20).collect::<Vec<u8>>());
        assert_eq!(&hls.segment(1).unwrap()[..], (20..30).collect::<Vec<u8>>());
        // The one being cut is not served yet.
        assert_eq!(hls.segment(2), None);
    }

    #[test]
    fn duration_from_the_tfdt_difference() {
        let mut hls = Hls::new(init(1), 90_000);
        // A key chunk at 0, one at 0.1 s whose own duration says 0.05 s, the next key at 1.5 s:
        // the segment lasts 1.5 s, not the chunks' 0.15 s.
        hls.push(&chunk(true, 0));
        hls.push(&Chunk {
            duration: 4500,
            ..chunk(false, 1)
        });
        hls.push(&chunk(true, 15));
        // The next one 2.6 s later: the target rounds up to 3.
        hls.push(&Chunk {
            time: 15 * 9000 + 234_000,
            ..chunk(true, 0)
        });
        let text = hls.playlist(KEY);
        assert!(text.contains("#EXT-X-TARGETDURATION:3\n"), "{text}");
        assert!(text.contains("#EXTINF:1.500,\n0.m4s"), "{text}");
        assert!(text.contains("#EXTINF:2.600,\n1.m4s"), "{text}");
    }

    #[test]
    fn a_tfdt_that_goes_back_falls_back_to_the_chunks() {
        let mut hls = Hls::new(init(1), 90_000);
        feed(&mut hls, 10, 0);
        for n in 11..15 {
            hls.push(&chunk(false, n));
        }
        // The next key chunk claims an earlier time: the chunks' own 0.5 s is used.
        hls.push(&chunk(true, 3));
        assert!(hls.playlist(KEY).contains("#EXTINF:0.500,\n0.m4s"));
    }

    #[test]
    fn five_listed_eight_kept() {
        let mut hls = Hls::new(init(1), 90_000);
        feed(&mut hls, 0, 12);
        let text = hls.playlist(KEY);
        assert!(text.contains("#EXT-X-MEDIA-SEQUENCE:7\n"), "{text}");
        let uris: Vec<&str> = text.lines().filter(|l| l.contains(".m4s")).collect();
        assert_eq!(uris, (7..12).map(|n| format!("{n}.m4s?k={KEY}")).collect::<Vec<_>>());
        assert_eq!(hls.segment(3), None);
        for n in 4..12 {
            assert!(hls.segment(n).is_some(), "segment {n}");
        }
        assert_eq!(hls.segment(12), None);
    }

    #[test]
    fn a_reset_is_a_discontinuity_with_the_numbers_kept() {
        let mut hls = Hls::new(init(1), 90_000);
        feed(&mut hls, 0, 3);
        // The old run's last segment, never finished, is dropped with the old run.
        hls.reset(init(2), 48_000);
        assert_eq!(&hls.init()[..], [2]);
        assert_eq!(hls.segment(0), None);
        let text = hls.playlist(KEY);
        assert!(text.contains("#EXT-X-MEDIA-SEQUENCE:3\n"), "{text}");
        assert!(!text.contains(".m4s"), "{text}");
        // The new run, at 48 kHz from 0 again.
        for n in 0..=20 {
            hls.push(&Chunk {
                time: n * 4800,
                duration: 4800,
                ..chunk(n % 10 == 0, n)
            });
        }
        let text = hls.playlist(KEY);
        assert!(
            text.ends_with(&format!(
                "#EXT-X-MAP:URI=\"init.mp4?k={KEY}\"\n\
                 #EXT-X-DISCONTINUITY\n#EXTINF:1.000,\n3.m4s?k={KEY}\n\
                 #EXTINF:1.000,\n4.m4s?k={KEY}\n"
            )),
            "{text}"
        );
        assert!(!text.contains("DISCONTINUITY-SEQUENCE"), "{text}");
        // Once the discontinuity leaves the playlist, the discontinuity sequence counts it.
        for n in 21..=80 {
            hls.push(&Chunk {
                time: n * 4800,
                duration: 4800,
                ..chunk(n % 10 == 0, n)
            });
        }
        let text = hls.playlist(KEY);
        assert!(text.contains("#EXT-X-DISCONTINUITY-SEQUENCE:1\n"), "{text}");
        assert!(!text.contains("#EXT-X-DISCONTINUITY\n"), "{text}");
        // And still once it is no longer kept either.
        for n in 81..=200 {
            hls.push(&Chunk {
                time: n * 4800,
                duration: 4800,
                ..chunk(n % 10 == 0, n)
            });
        }
        assert!(hls.segment(3).is_none());
        assert!(hls.playlist(KEY).contains("#EXT-X-DISCONTINUITY-SEQUENCE:1\n"));
    }

    #[test]
    fn a_reset_before_any_segment_is_no_discontinuity() {
        let mut hls = Hls::new(init(1), 90_000);
        hls.push(&chunk(true, 0));
        hls.reset(init(2), 90_000);
        feed(&mut hls, 0, 1);
        let text = hls.playlist(KEY);
        assert!(!text.contains("DISCONTINUITY"), "{text}");
        assert!(text.contains("#EXT-X-MEDIA-SEQUENCE:0\n#"), "{text}");
    }

    #[test]
    fn a_segment_without_a_key_for_10_s_is_dropped() {
        let mut hls = Hls::new(init(1), 90_000);
        hls.push(&chunk(true, 0));
        for n in 1..=100 {
            hls.push(&chunk(false, n));
        }
        // 10.1 s: dropped; the next key chunk starts clean and the target stays 1.
        feed(&mut hls, 110, 1);
        assert_eq!(&hls.segment(0).unwrap()[..], (110..120).collect::<Vec<u8>>());
        assert!(hls.playlist(KEY).contains("#EXT-X-TARGETDURATION:1\n"));
    }

    /// 10 s of `isofmp4mux` output (x264 at 30 fps with a key frame every second, AAC).
    const STREAM: &[u8] = include_bytes!("../tests/data/stream-x264.mp4");

    #[test]
    fn recorded_stream() {
        let mut chunker = Chunker::new();
        let pieces = chunker.push(STREAM);
        let Piece::Init { bytes, timescale, .. } = &pieces[0] else {
            panic!("the first piece is the init segment");
        };
        let mut hls = Hls::new(bytes.clone(), *timescale);
        let mut joined = Vec::new();
        for piece in &pieces[1..] {
            let Piece::Chunk(c) = piece else { panic!() };
            hls.push(c);
            joined.extend_from_slice(&c.bytes);
        }
        let text = hls.playlist(KEY);
        let durations: Vec<f64> = text
            .lines()
            .filter_map(|l| l.strip_prefix("#EXTINF:"))
            .map(|l| l.trim_end_matches(',').parse().unwrap())
            .collect();
        assert_eq!(durations.len(), 5, "{text}");
        assert!(durations.iter().all(|d| (0.4..=1.1).contains(d)), "{text}");
        assert!(text.contains("#EXT-X-TARGETDURATION:1\n"), "{text}");
        // The kept segments, in order, are the stream's bytes up to the last key chunk.
        let first = text
            .lines()
            .find_map(|l| l.strip_suffix(&format!(".m4s?k={KEY}")))
            .unwrap()
            .parse::<u64>()
            .unwrap();
        let kept: Vec<u8> = (first - 3..first + 5)
            .flat_map(|n| hls.segment(n).unwrap().to_vec())
            .collect();
        let at = joined
            .windows(kept.len())
            .position(|w| w == kept)
            .expect("the segments are a stretch of the stream");
        // The segment still being cut is not among them.
        assert!(at + kept.len() < joined.len());
        // Each segment starts on a chunk's first box.
        for n in first - 3..first + 5 {
            let s = hls.segment(n).unwrap();
            assert!(&s[4..8] == b"moof" || &s[4..8] == b"styp", "segment {n}");
        }
    }
}
