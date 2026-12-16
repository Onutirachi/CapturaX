# Contract: Platform Additions

Adds to the recording's [platform contract](../../20261126-171330-recording/contracts/platform.md).
No code outside `crates/platform` calls these OS APIs (constitution IV, FR-041); the boundary test
(`app/tests/platform_boundary.rs`) gains `crates/live`.

## `net` (NEW, research R13)

```rust
/// The IPv4 address of the interface that holds the default route (FR-014). None: no network.
/// Windows: GetBestRoute2 + GetAdaptersAddresses. Linux: /proc/net/route + getifaddrs.
pub fn local_ipv4() -> Option<Ipv4Addr>;

/// A global unicast IPv6 address of this PC (2000::/3, not deprecated, not tentative, preferred
/// lifetime > 0), a stable one before a temporary one (FR-015). None: the IPv6 link is not shown.
/// Windows: GetAdaptersAddresses (SuffixOrigin Random = temporary; DadState Preferred only).
/// Linux: /proc/net/if_inet6 (flag 0x01 temporary, 0x20 deprecated, 0x40 tentative, 0x08 duplicate;
/// scope 00 global). Teredo (2001::/32) and 6to4 (2002::/16) are never picked; on Windows only
/// interfaces that are up and not tunnels are read.
pub fn global_ipv6() -> Option<Ipv6Addr>;

/// The live server's socket (research R6, probe P3): `[::]:port` with `IPV6_V6ONLY` off
/// (`0.0.0.0:port` where the PC has IPv6 disabled); on Windows `SO_EXCLUSIVEADDRUSE` before
/// `bind`, on Linux `SO_REUSEADDR` (the port listens again at once after a live, T084). The error is read by `live::BindError::from`.
pub fn listen(port: u16) -> io::Result<TcpListener>;

/// Is `port` free to listen on (the idle Access check, FR-013)? `listen`, released at once.
pub fn port_free(port: u16) -> bool;
```

Pure helpers (parsing `/proc/net/route` and `/proc/net/if_inet6` lines, the stable-first pick)
are unit tested on every system. No network traffic.

## `uptime` (NEW, research R16)

```rust
/// The time since the system started, what it slept included (`Instant` leaves the sleep out on
/// Linux). A change of the clock does not move it.
/// Windows: QueryInterruptTime. Linux: CLOCK_BOOTTIME.
pub fn uptime() -> Duration;
```

## `tray` and `taskbar` (research R17)

```rust
pub enum Activity { Idle, Recording, Streaming, Both }
/// Replaces the recording's two-state icon (FR-037).
pub fn set_activity(tray: &Tray, activity: Activity);
/// Windows: the icon of the window's taskbar button, the tray's variant given by the app;
/// Linux: no-op (no badge on KDE, recording research R15).
pub fn set_taskbar_icon(window: &Window, icon: IconImage<'_>);
```

The tray menu's items are given by the app as today; the live adds **Live** / **Stop live**.
