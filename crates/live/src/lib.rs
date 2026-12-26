//! The direct link live (spec 20261210-141616-direct-link, plan "Structure Decision"): everything
//! that faces the network. Bytes from the live's pipeline come in, states go out. No GStreamer
//! and no OS calls: the PC's addresses come from `crates/platform` through the app.

/// The viewer page embedded in the binary (research R7).
pub mod assets;
/// The muxer's boxes regrouped into the init segment and ~100 ms chunks (research R4).
pub mod chunks;
/// Who a limit counts: an IPv4 address or an IPv6 /64 network.
pub mod clients;
/// Status to the page through Server-Sent Events (research R8).
pub mod events;
/// HLS segments cut from the same chunks, for the fallback (research R5).
pub mod hls;
/// The link states and the address picks (research R13, R15).
pub mod links;
/// The HTTP server: one dual-stack socket, std threads, `httparse` (research R6).
pub mod server;
/// The STUN request for the public IPv4 (research R15).
pub mod stun;
/// The small UPnP IGD client: IPv4 mappings and IPv6 pinholes (research R14).
pub mod upnp;
/// Viewer keys, the password throttle, the viewer count and limit (research R9, R11).
pub mod viewers;
