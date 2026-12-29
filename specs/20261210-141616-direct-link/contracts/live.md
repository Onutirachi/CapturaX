# Contract: `crates/live` and the `crates/record` Additions

## `crates/record` additions (research R3, R10)

```rust
pub enum Output {
    /// Today's recording: a fragmented MP4 file.
    File(PathBuf),
    /// The live: `isofmp4mux fragment-duration=1 s chunk-duration=100 ms` into an appsink
    /// (research R2).
    /// `on_bytes` gets the muxer's output in order, on the streaming thread; it must not block.
    Stream { on_bytes: OnBytes },
}
pub type OnBytes = Arc<dyn Fn(&[u8]) + Send + Sync>;

impl Output {
    /// The file a recording writes; none for a stream.
    pub fn file(&self) -> Option<&Path>;
}

/// `Plan::audio_kbps` values.
pub const RECORDING_AUDIO_KBPS: u32 = 160;
pub const LIVE_AUDIO_KBPS: u32 = 128;

pub enum Tracks {
    /// Mix first, then one track per source (the recording, FR-021 there).
    Separate,
    /// The mix only (the live, FR-009): sources go straight into the mixer.
    MixOnly,
}

pub struct Plan {
    // … the recording's fields; `path` moves into `output` …
    pub output: Output,
    pub tracks: Tracks,
    /// Per AAC track: 160 for a recording, 128 for the live.
    pub audio_kbps: u32,
    /// The input's size when it differs from `width × height` (a lower device mode, or a screen
    /// session sized for the recording): scaled with borders in the pipeline (research R10).
    pub input_size: Option<(u32, u32)>,
    /// Low-delay encoder settings (`configure_live`, research R3).
    pub live: bool,
}

/// The recording's `configure` with a GOP of 2 s plus each element's low-delay settings
/// (research R3).
pub fn configure_live(encoder: &gst::Element, bitrate_kbps: u32, fps: u32);
/// `order`'s H.264 entry: the live's encoder (FR-011).
pub fn live_encoder(validated: &[Encoder], preferred: Option<Vendor>) -> Option<Encoder>;

/// Research R10's table (H.264 only).
pub fn live_auto_kbps(height: u32, fps: u32) -> u32;
/// "≈ X Mbps/viewer": video + 0.128, one decimal.
pub fn mbps_per_viewer(video_kbps: u32) -> f64;
```

`Recorder` is unchanged otherwise: `start`, `zero`, `video`, `audio`, `set_volume`,
`set_input_range`, `still` (the live screenshot, FR-036), `stop`, `stats`. With
`Output::Stream`, `RecordEvent::Size` is not sent and `Finished` follows `stop()` within 1 s;
`Started` means the first bytes reached `on_bytes` (the init segment), and `stats().size`
counts the bytes given to it.

## `crates/live` (new: `capturax-live`)

No GStreamer and no OS call (constitution IV). Bytes in, states out.

```rust
/// Research R4: the muxer's bytes → init segment, chunks, key flags.
pub struct Chunker { /* … */ }
impl Chunker {
    pub fn new() -> Chunker;
    /// Returns what became complete: the init segment once, then chunks.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Piece>;
}
pub enum Piece { Init { bytes: Bytes, codecs: String, timescale: u32 }, Chunk(Chunk) }
pub struct Chunk { pub bytes: Bytes, pub key: bool, pub time: u64 /* timescale units */, pub duration: u64 }

/// Research R5: segments and the playlist, from the same chunks.
pub struct Hls { /* … */ }
impl Hls {
    /// A run's init segment and video timescale (`Piece::Init`).
    pub fn new(init: Bytes, timescale: u32) -> Hls;
    /// A new run: its init replaces the old one, the old run's segments are forgotten, the
    /// numbers go on and the next segment is a discontinuity.
    pub fn reset(&mut self, init: Bytes, timescale: u32);
    pub fn init(&self) -> Bytes;
    pub fn push(&mut self, chunk: &Chunk);
    pub fn playlist(&self, key: &str) -> String;
    pub fn segment(&self, number: u64) -> Option<Bytes>;
}

pub struct Config {
    /// Empty: no password (FR-018).
    pub password: String,
    /// 0: unlimited (FR-017).
    pub viewer_limit: u32,
    pub look: Look,              // background, watermark, shadow (FR-026)
    pub debug_time: bool,        // /api/time (research R18)
}

pub enum ServerEvent {
    /// The number of viewers changed (FR-025).
    Viewers(u32),
    /// The first key chunk of a run is served (Go live: the live begins; Apply: done).
    Serving,
}

/// `platform::net::listen`'s error, read (research R6, P3): `AddrInUse` → `InUse`, any other
/// error → `Refused`; a refusal is the Port closed state (FR-013, FR-033).
pub enum BindError { InUse, Refused(String) }
impl From<std::io::Error> for BindError;

/// Research R6. Serves on the listener the app bound with `platform::net::listen` (the bind is
/// an OS call, constitution IV).
pub struct Server { /* acceptor and connection threads */ }
impl Server {
    pub fn start(listener: TcpListener, config: Config, on_event: impl Fn(ServerEvent) + Send + Sync + 'static) -> Server;
    /// The live pipeline's `Output::Stream` callback: feeds the chunker of the current run.
    /// Take one per pipeline, after `restart`: a callback taken before the last `restart` drops
    /// its bytes, so the old pipeline's last bytes never mix with the new run's.
    pub fn input(&self) -> Arc<dyn Fn(&[u8]) + Send + Sync>;
    /// Apply (research R16): `restarting` to pages, media connections closed; the next input's
    /// init segment starts the new run. A changed password revokes every key (`password`).
    pub fn restart(&self, password: String, look: Look);
    pub fn set_viewer_limit(&self, limit: u32);
    /// A minimized window source (FR-007): `minimized` / `live` to pages.
    pub fn set_minimized(&self, minimized: bool);
    /// Stop (FR-020): `ended`, every connection and the socket closed within 1 s; returns then.
    pub fn stop(self);
    pub fn stats(&self) -> ServerStats;   // contracts/stats.md
}

/// Totals since `start`; the app's `[live]` line shows the differences over 5 s.
pub struct ServerStats {
    pub chunks: u64,      // chunks out of the chunker, every run
    pub bytes_out: u64,   // bytes written to every connection (heads and bodies)
    pub viewers: u32,     // the count now
    pub skips: u64,       // times a slow stream viewer skipped to the next key chunk
}
```

Viewer keys live until a password change or the end of the live, at most 1024: a key minted
past it drops the key unused the longest among those holding no place and not counted, so a
flood of key requests cannot grow the table and a watching viewer is never dropped. A page
whose key is refused (`403` on `/api/events`) asks for a new one.

Before a run's first key chunk (Go live, and after `restart` until the new run's), the media
routes answer `503` and `/api/status` says `restarting`; `/live.mp4`'s `X-Codecs` is the
chunker's codec string (`avc1.64001f,mp4a.40.2`).

### `upnp` (research R14)

```rust
pub struct Router { /* the services found */ }
pub struct Service { pub kind: &'static str /* the service type */, pub control_url: String }
pub enum Opening {
    Port { port: u16, client: Ipv4Addr },
    Pinhole { id: u16, client: Ipv6Addr },
}
pub enum UpnpError {
    NoAnswer,
    Refused(u16 /* UPnP error code */),
    Conflict,
    Unsupported,       // the router has no service for it (most have none for the IPv6 firewall)
    Network(String),
}

/// SSDP from `local` (the default route's IPv4), at most `wait`.
pub fn discover(local: Ipv4Addr, wait: Duration) -> Result<Router, UpnpError>;
/// The same, the search sent to `ssdp` (the tests' fake router).
pub fn discover_at(ssdp: SocketAddrV4, local: Ipv4Addr, wait: Duration) -> Result<Router, UpnpError>;
impl Router {
    pub fn external_ipv4(&self) -> Result<Ipv4Addr, UpnpError>;
    /// The current mapping of `port` (TCP), if any: its internal client.
    pub fn mapping(&self, port: u16) -> Result<Option<Ipv4Addr>, UpnpError>;
    /// Lease 3600 s; `725` retried with lease 0.
    pub fn add_mapping(&self, port: u16, client: Ipv4Addr) -> Result<Opening, UpnpError>;
    pub fn add_pinhole(&self, client: Ipv6Addr, port: u16) -> Result<Opening, UpnpError>;
    /// Renews a lease (every 20 minutes during a live); a mapping is made again.
    pub fn renew(&self, opening: &Opening) -> Result<(), UpnpError>;
    /// An opening the router no longer has counts as removed.
    pub fn remove(&self, opening: &Opening) -> Result<(), UpnpError>;
    /// The service that made `opening`, saved with it (settings-file.md "openings").
    pub fn service(&self, opening: &Opening) -> Option<&Service>;
}
/// For the crash cleanup at the next start (FR-016): rebuilt from a saved opening's `service` and
/// `router`; it serves only openings of that kind. None for a service type the live does not use.
pub fn router_at(service: &str, control_url: &str) -> Option<Router>;
```

Every call blocks, at most 2 s for each request: the app runs them on a thread. Requests go only to
a private, link-local or loopback IPv4 address, whatever an answer or the settings file says.

The description scanner and the SOAP bodies are pure functions, tested with saved router
descriptions in `tests/data/`.

### `stun` (research R15)

```rust
pub const SERVERS: [&str; 2] = ["stun.cloudflare.com:3478", "stun.l.google.com:19302"];
/// Each server in turn: one Binding request, the same bytes again after 0.5 s, 1.5 s in all; the mapped IPv4 address.
pub fn public_ipv4() -> Option<Ipv4Addr>;
pub fn request(transaction: [u8; 12]) -> [u8; 20];                       // pure
pub fn mapped_address(answer: &[u8], transaction: [u8; 12]) -> Option<SocketAddr>; // pure
```

### `links` (data-model.md "Link")

```rust
pub struct Found {
    pub public_address: Option<String>,   // the settings' (FR-030)
    pub upnp_enabled: bool,
    pub port: u16,
    pub port_held_elsewhere: bool,
    pub router: Option<RouterFound>,      // external address, mapping state (made, possible, refused, conflict)
    pub stun: Option<Ipv4Addr>,
    pub local_ipv4: Option<Ipv4Addr>,
    pub global_ipv6: Option<Ipv6Addr>,
    pub pinhole: Option<Ipv6Addr>,        // the address the router lets inbound IPv6 in for
}
/// FR-013–FR-015: the three links, IPv6 None when there is no global address.
pub fn links(found: &Found) -> [Option<Link>; 3];
pub fn is_cgnat(address: Ipv4Addr) -> bool;   // private ranges and 100.64.0.0/10
pub fn valid_public_address(text: &str) -> bool;   // FR-030: IPv4 or host name
pub struct RouterFound { pub external: Option<Ipv4Addr> /* 0.0.0.0 reads as none */, pub mapping: Mapping }
pub enum Mapping { Made, Possible, Refused, Conflict }
pub enum Path { Ipv4, Ipv6, Local }   // the order of `links`' array
impl Card { pub fn action(self) -> Option<CardAction>; }   // SettingsPort | SettingsPublicAddress
impl Link { pub fn url(&self) -> Option<String>; }          // None while the address is unknown
```
