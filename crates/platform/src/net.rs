//! The PC's network side for the live (spec 20261210-141616-direct-link, contracts/platform.md
//! "net"): the server's listening socket (research R6, probe P3) and the PC's own addresses for
//! the links (research R13, probe P5). Nothing here sends a packet.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};

use socket2::{Domain, Protocol, Socket, Type};

use crate::os;

/// Connections the system queues before the server accepts them.
const BACKLOG: i32 = 128;

/// The live server's socket: one socket on `[::]:port` with `IPV6_V6ONLY` off, so IPv4, IPv6 and
/// the local network reach one server (FR-016), or `0.0.0.0:port` where the PC has IPv6
/// disabled. On Windows the socket is exclusive (`SO_EXCLUSIVEADDRUSE`, probe P3): without it the
/// bind succeeds beside another program holding the port on `0.0.0.0`, `127.0.0.1` or IPv6 only,
/// and that program gets the IPv4 connections. On Linux it takes `SO_REUSEADDR`, so the port
/// listens again at once after a live (T084). Another program on the port is `AddrInUse`.
pub fn listen(port: u16) -> io::Result<TcpListener> {
    let (socket, address): (Socket, SocketAddr) = match dual_stack() {
        Some(socket) => (socket, (Ipv6Addr::UNSPECIFIED, port).into()),
        None => (
            Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?,
            (Ipv4Addr::UNSPECIFIED, port).into(),
        ),
    };
    os::net::make_exclusive(&socket)?;
    socket.bind(&address.into())?;
    socket.listen(BACKLOG)?;
    Ok(socket.into())
}

/// Is `port` free to listen on (the idle Access check, FR-013)? Binds as [`listen`] does and
/// releases the port at once.
pub fn port_free(port: u16) -> bool {
    listen(port).is_ok()
}

/// The IPv4 address of the interface that holds the default route: the Local link (FR-014).
/// None: no network. Windows: `GetBestRoute2` and `GetAdaptersAddresses`; Linux:
/// `/proc/net/route` and `getifaddrs`.
pub fn local_ipv4() -> Option<Ipv4Addr> {
    os::net::local_ipv4()
}

/// The router the PC's IPv4 default route goes through (FR-018). None: no network, or a route with
/// no router (a VPN's or a modem's direct link). Windows: `GetBestRoute2`; Linux: `/proc/net/route`.
pub fn default_gateway() -> Option<Ipv4Addr> {
    os::net::default_gateway()
}

/// A global unicast IPv6 address of this PC, a stable one before a temporary one (FR-015). None:
/// the IPv6 link is not shown. Windows: `GetAdaptersAddresses`; Linux: `/proc/net/if_inet6`.
pub fn global_ipv6() -> Option<Ipv6Addr> {
    os::net::global_ipv6()
}

/// One unicast IPv6 address as the system lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ipv6Entry {
    pub address: Ipv6Addr,
    /// A privacy address that changes over time (Windows `IpSuffixOriginRandom`, Linux flag
    /// `0x01`).
    pub temporary: bool,
    /// Neither deprecated, tentative nor a duplicate, with a preferred lifetime left where the
    /// system gives one.
    pub usable: bool,
}

/// The IPv6 link's address (research R13): a usable global unicast address, the first stable one,
/// else the first temporary one.
pub(crate) fn pick_ipv6(entries: impl IntoIterator<Item = Ipv6Entry>) -> Option<Ipv6Addr> {
    let mut temporary = None;
    for entry in entries {
        if !entry.usable || !is_global_unicast(entry.address) {
            continue;
        }
        if !entry.temporary {
            return Some(entry.address);
        }
        temporary.get_or_insert(entry.address);
    }
    temporary
}

/// `2000::/3`, but not the tunnels' addresses that friends cannot reach the PC through: Teredo
/// (`2001::/32`) and 6to4 (`2002::/16`). ULA (`fc00::/7`), link-local and loopback are outside
/// `2000::/3` already.
fn is_global_unicast(address: Ipv6Addr) -> bool {
    let [first, second, ..] = address.segments();
    first & 0xe000 == 0x2000 && !(first == 0x2001 && second == 0) && first != 0x2002
}

/// The Local link's address among the default route interface's IPv4 addresses: the first that is
/// neither loopback, link-local (`169.254.0.0/16`, no DHCP answer) nor unspecified.
pub(crate) fn pick_ipv4(addresses: impl IntoIterator<Item = Ipv4Addr>) -> Option<Ipv4Addr> {
    addresses
        .into_iter()
        .find(|a| !a.is_loopback() && !a.is_link_local() && !a.is_unspecified())
}

/// A route's next hop as a router's address: `0.0.0.0` says the route has none.
pub(crate) fn next_hop(address: Ipv4Addr) -> Option<Ipv4Addr> {
    (!address.is_unspecified()).then_some(address)
}

/// The interface and the router of the default route in `/proc/net/route` (columns `Iface
/// Destination Gateway Flags RefCnt Use Metric Mask …`, hexadecimal): destination and mask
/// `00000000`, the route up (flag `0x1`); the lowest metric when there are several. The file prints
/// an address as the number its bytes make in memory: `0100A8C0` is `192.168.0.1` on a
/// little-endian PC.
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux calls it; tested on every system")
)]
pub(crate) fn default_route(route: &str) -> Option<(&str, Option<Ipv4Addr>)> {
    route
        .lines()
        .skip(1)
        .filter_map(|line| {
            let columns: Vec<&str> = line.split_whitespace().collect();
            let [name, destination, gateway, flags, _refs, _use, metric, mask, ..] = columns[..] else {
                return None;
            };
            let up = u32::from_str_radix(flags, 16).ok()? & 0x1 != 0;
            let default = destination == "00000000" && mask == "00000000";
            if !default || !up {
                return None;
            }
            let gateway = Ipv4Addr::from(u32::from_str_radix(gateway, 16).ok()?.to_ne_bytes());
            Some((metric.parse::<u32>().ok()?, name, next_hop(gateway)))
        })
        .min_by_key(|(metric, ..)| *metric)
        .map(|(_, name, gateway)| (name, gateway))
}

/// `/proc/net/if_inet6`'s lines (the address in 32 hexadecimal digits, interface index, prefix
/// length, scope, flags, name). Usable: scope `00` (global) and none of the flags duplicate found
/// (`0x08`), deprecated (`0x20`) or tentative (`0x40`). The file has no lifetimes; the deprecated
/// flag stands for an ended preferred lifetime.
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux calls it; tested on every system")
)]
pub(crate) fn parse_if_inet6(text: &str) -> Vec<Ipv6Entry> {
    const TEMPORARY: u32 = 0x01;
    const DAD_FAILED: u32 = 0x08;
    const DEPRECATED: u32 = 0x20;
    const TENTATIVE: u32 = 0x40;
    text.lines()
        .filter_map(|line| {
            let columns: Vec<&str> = line.split_whitespace().collect();
            let [hex, _index, _prefix, scope, flags, ..] = columns[..] else {
                return None;
            };
            if hex.len() != 32 {
                return None;
            }
            let address = Ipv6Addr::from(u128::from_str_radix(hex, 16).ok()?);
            let scope = u32::from_str_radix(scope, 16).ok()?;
            let flags = u32::from_str_radix(flags, 16).ok()?;
            Some(Ipv6Entry {
                address,
                temporary: flags & TEMPORARY != 0,
                usable: scope == 0 && flags & (DAD_FAILED | DEPRECATED | TENTATIVE) == 0,
            })
        })
        .collect()
}

/// An IPv6 address from `GetAdaptersAddresses`: temporary when its suffix is random, usable only
/// in the Preferred duplicate check state with a preferred lifetime left.
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn windows_ipv6_entry(
    address: Ipv6Addr,
    random_suffix: bool,
    dad_preferred: bool,
    preferred_lifetime: u32,
) -> Ipv6Entry {
    Ipv6Entry {
        address,
        temporary: random_suffix,
        usable: dad_preferred && preferred_lifetime > 0,
    }
}

/// An IPv6 socket that also takes IPv4; None where the PC has IPv6 disabled.
fn dual_stack() -> Option<Socket> {
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP)).ok()?;
    socket.set_only_v6(false).ok()?;
    Some(socket)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    #[test]
    fn a_listener_takes_ipv4_and_ipv6() {
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        for address in ["127.0.0.1", "::1"] {
            let mut client = TcpStream::connect((address, port)).unwrap();
            let (mut server, _) = listener.accept().unwrap();
            client.write_all(b"x").unwrap();
            let mut byte = [0u8];
            server.read_exact(&mut byte).unwrap();
            assert_eq!(&byte, b"x", "{address}");
        }
    }

    #[test]
    fn a_second_listener_on_the_port_is_in_use() {
        let first = listen(0).unwrap();
        let port = first.local_addr().unwrap().port();
        assert_eq!(listen(port).unwrap_err().kind(), io::ErrorKind::AddrInUse);
        assert!(!port_free(port));
        drop(first);
        assert!(port_free(port));
    }

    /// T043 on CachyOS: the server closes its connections at Stop, which leaves them in
    /// `TIME_WAIT` on the port; the next Go live must still listen there at once.
    #[test]
    fn the_port_listens_again_right_after_a_live() {
        let listener = listen(0).unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut clients = Vec::new();
        for _ in 0..3 {
            let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let (server, _) = listener.accept().unwrap();
            drop(server);
            let mut rest = Vec::new();
            client.read_to_end(&mut rest).unwrap();
            clients.push(client);
        }
        drop(listener);
        drop(clients);
        assert!(port_free(port));
        let again = listen(port).unwrap();
        assert_eq!(again.local_addr().unwrap().port(), port);
    }

    /// Probe P3: another program on `127.0.0.1` or `0.0.0.0` of the port. On Windows only the
    /// exclusive socket sees it; on Linux a dual-stack bind refuses it anyway.
    #[test]
    fn a_program_on_ipv4_only_holds_the_port() {
        for holder in ["127.0.0.1:0", "0.0.0.0:0"] {
            let other = TcpListener::bind(holder).unwrap();
            let port = other.local_addr().unwrap().port();
            assert_eq!(listen(port).unwrap_err().kind(), io::ErrorKind::AddrInUse, "{holder}");
            assert!(!port_free(port), "{holder}");
        }
    }

    #[test]
    fn a_program_on_ipv6_only_holds_the_port() {
        let other = Socket::new(Domain::IPV6, Type::STREAM, None).unwrap();
        other.set_only_v6(true).unwrap();
        other
            .bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)).into())
            .unwrap();
        other.listen(1).unwrap();
        let port = other.local_addr().unwrap().as_socket().unwrap().port();
        assert_eq!(listen(port).unwrap_err().kind(), io::ErrorKind::AddrInUse);
    }

    /// Probe P5's dumps (tests/data/net/README.md).
    fn dump(name: &str) -> String {
        let path = format!("{}/tests/data/net/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(path).unwrap()
    }

    fn v6(text: &str) -> Ipv6Addr {
        text.parse().unwrap()
    }

    #[test]
    fn the_linux_default_route_is_on_enp3s0() {
        let router = Ipv4Addr::new(192, 168, 0, 1);
        assert_eq!(default_route(&dump("linux-route.txt")), Some(("enp3s0", Some(router))));
    }

    #[test]
    fn the_lowest_metric_default_route_up_wins() {
        let route = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n\
                     wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\n\
                     eth1\t00000000\t0102A8C0\t0002\t0\t0\t10\t00000000\n\
                     eth0\t00000000\t0100A8C0\t0003\t0\t0\t100\t00000000\n\
                     eth0\t0000A8C0\t00000000\t0001\t0\t0\t5\t00FFFFFF\n";
        // eth1 is down (no 0x1 flag); the subnet route is not a default route.
        assert_eq!(
            default_route(route),
            Some(("eth0", Some(Ipv4Addr::new(192, 168, 0, 1))))
        );
    }

    #[test]
    fn a_default_route_with_no_router_keeps_its_interface() {
        let route = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n\
                     tun0\t00000000\t00000000\t0001\t0\t0\t50\t00000000\n\
                     eth0\t00000000\t0100A8C0\t0003\t0\t0\t100\t00000000\n";
        assert_eq!(default_route(route), Some(("tun0", None)));
    }

    #[test]
    fn no_default_route_is_no_interface() {
        let route = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n\
                     eth0\t0000A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\n";
        assert_eq!(default_route(route), None);
        assert_eq!(default_route(""), None);
    }

    #[test]
    fn the_cachyos_pc_has_no_global_ipv6() {
        let entries = parse_if_inet6(&dump("linux-if_inet6.txt"));
        assert_eq!(entries.len(), 2);
        assert_eq!(pick_ipv6(entries), None);
    }

    #[test]
    fn the_stable_global_ipv6_is_picked_on_linux() {
        let entries = parse_if_inet6(&dump("linux-if_inet6-global.txt"));
        assert_eq!(entries.len(), 7);
        assert_eq!(
            pick_ipv6(entries.iter().copied()),
            Some(v6("2001:db8:1:0:52c0:3f2d:b414:1453"))
        );
        let flags = |address: &str| {
            let entry = entries.iter().find(|e| e.address == v6(address)).unwrap();
            (entry.temporary, entry.usable)
        };
        assert_eq!(flags("2001:db8:1::10"), (true, true));
        assert_eq!(flags("2001:db8:1:0:a1b2:c3d4:e5f6:718"), (true, false));
        assert_eq!(flags("2001:db8:1::99"), (false, false));
        assert_eq!(flags("fe80::52c0:3f2d:b414:1453"), (false, false));
        // Without the stable address the temporary one is taken.
        let without_stable = entries
            .iter()
            .copied()
            .filter(|e| e.address != v6("2001:db8:1:0:52c0:3f2d:b414:1453"));
        assert_eq!(pick_ipv6(without_stable), Some(v6("2001:db8:1::10")));
    }

    #[test]
    fn malformed_if_inet6_lines_are_skipped() {
        let text = "zz\n2001db8 02 40 00 00 eth0\n\
                    20010db8000100000000000000000010 02 40 00\n\
                    20010db8000100000000000000000011 02 40 00 00 eth0\n";
        let entries = parse_if_inet6(text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].address, v6("2001:db8:1::11"));
    }

    #[test]
    fn ula_tunnels_and_loopback_are_never_picked() {
        let stable = |address: &str| Ipv6Entry {
            address: v6(address),
            temporary: false,
            usable: true,
        };
        for address in [
            "fd00::abcd",
            "fe80::1",
            "::1",
            "2001:0:4136:e378::1",
            "2002:c000:204::1",
            "ff02::1",
        ] {
            assert_eq!(pick_ipv6([stable(address)]), None, "{address}");
        }
        assert_eq!(pick_ipv6([stable("2a02:8070::1")]), Some(v6("2a02:8070::1")));
        assert_eq!(pick_ipv6([stable("3fff::1")]), Some(v6("3fff::1")));
    }

    /// The Windows dumps: `Get-NetIPAddress`'s table (the one `GetAdaptersAddresses` reads) and the
    /// default route's interface from `Get-NetRoute`.
    struct WindowsAddress {
        interface: u32,
        address: std::net::IpAddr,
        entry: Option<Ipv6Entry>,
    }

    fn windows_addresses() -> Vec<WindowsAddress> {
        dump("windows-addresses.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let c: Vec<&str> = line.split('\t').collect();
                let interface = c[0].parse().unwrap();
                let address: std::net::IpAddr = c[2].parse().unwrap();
                let preferred = if c[7] == "infinite" {
                    u32::MAX
                } else {
                    c[7].parse().unwrap()
                };
                let entry = match address {
                    std::net::IpAddr::V6(v6) => {
                        Some(windows_ipv6_entry(v6, c[5] == "Random", c[6] == "Preferred", preferred))
                    }
                    std::net::IpAddr::V4(_) => None,
                };
                WindowsAddress {
                    interface,
                    address,
                    entry,
                }
            })
            .collect()
    }

    fn windows_default_interface() -> u32 {
        let routes = dump("windows-routes.txt");
        let line = routes.lines().find(|l| !l.starts_with('#')).unwrap();
        let c: Vec<&str> = line.split('\t').collect();
        assert_eq!(c[1], "0.0.0.0/0");
        c[0].parse().unwrap()
    }

    #[test]
    fn the_windows_local_ipv4_is_the_default_route_interface_s() {
        let addresses = windows_addresses();
        let interface = windows_default_interface();
        assert_eq!(interface, 10);
        let on_route = addresses
            .iter()
            .filter(|a| a.interface == interface)
            .filter_map(|a| match a.address {
                std::net::IpAddr::V4(v4) => Some(v4),
                std::net::IpAddr::V6(_) => None,
            });
        assert_eq!(pick_ipv4(on_route), Some(Ipv4Addr::new(192, 168, 0, 10)));
        // The other interfaces have only Hyper-V's NAT switch and link-local addresses.
        for other in [4, 9, 16, 17] {
            let v4 = addresses
                .iter()
                .filter(|a| a.interface == other)
                .filter_map(|a| match a.address {
                    std::net::IpAddr::V4(v4) => Some(v4),
                    std::net::IpAddr::V6(_) => None,
                });
            assert_eq!(pick_ipv4(v4), None, "interface {other}");
        }
    }

    #[test]
    fn the_windows_pc_has_no_global_ipv6() {
        let entries = windows_addresses().into_iter().filter_map(|a| a.entry);
        assert_eq!(pick_ipv6(entries), None);
    }

    #[test]
    fn windows_ipv6_states() {
        let address = v6("2a02:8070::5");
        assert_eq!(
            pick_ipv6([windows_ipv6_entry(address, false, true, 3600)]),
            Some(address)
        );
        // Deprecated (no preferred lifetime left), tentative or duplicate.
        assert_eq!(pick_ipv6([windows_ipv6_entry(address, false, true, 0)]), None);
        assert_eq!(pick_ipv6([windows_ipv6_entry(address, false, false, 3600)]), None);
        let temporary = v6("2a02:8070::77");
        assert_eq!(
            pick_ipv6([
                windows_ipv6_entry(temporary, true, true, 3600),
                windows_ipv6_entry(address, false, true, 3600),
            ]),
            Some(address)
        );
    }

    #[test]
    fn link_local_and_loopback_ipv4_are_never_picked() {
        let picks = [
            Ipv4Addr::new(169, 254, 82, 182),
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::new(10, 0, 0, 7),
        ];
        assert_eq!(pick_ipv4(picks), Some(Ipv4Addr::new(10, 0, 0, 7)));
        assert_eq!(pick_ipv4([]), None);
    }

    /// The real calls on this PC: they answer without a panic, and what they give passes the
    /// picks' rules. No packet is sent.
    #[test]
    fn this_pc_s_addresses() {
        if let Some(v4) = local_ipv4() {
            assert!(!v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified(), "{v4}");
        }
        if let Some(router) = default_gateway() {
            assert!(!router.is_loopback() && !router.is_unspecified(), "{router}");
            assert_ne!(Some(router), local_ipv4());
        }
        if let Some(v6) = global_ipv6() {
            assert!(is_global_unicast(v6), "{v6}");
        }
        eprintln!(
            "local_ipv4 {:?}, default_gateway {:?}, global_ipv6 {:?}",
            local_ipv4(),
            default_gateway(),
            global_ipv6()
        );
    }
}
