//! The live server's socket and the PC's addresses on Linux (research R6, R13, probe P3).

use std::ffi::CStr;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr};

use socket2::Socket;

/// `SO_REUSEADDR`, before `bind`: without it the port stays refused for about a minute after a
/// live, while the connections the server closed wait in `TIME_WAIT` (T043 on CachyOS: Go live
/// after Stop failed, and Access read the port as closed). On Linux it frees only that: a bind
/// still fails with `AddrInUse` beside a socket listening on the port, whatever its options
/// (`SO_REUSEPORT`, which would share the port, is not set).
pub(crate) fn make_exclusive(socket: &Socket) -> io::Result<()> {
    socket.set_reuse_address(true)
}

/// The default route interface's IPv4 address (research R13): `/proc/net/route`, then that
/// interface's addresses from `getifaddrs`.
pub(crate) fn local_ipv4() -> Option<Ipv4Addr> {
    let route = std::fs::read_to_string("/proc/net/route").ok()?;
    let (interface, _) = crate::net::default_route(&route)?;
    crate::net::pick_ipv4(interface_ipv4(interface))
}

/// The default route's router, from `/proc/net/route`.
pub(crate) fn default_gateway() -> Option<Ipv4Addr> {
    let route = std::fs::read_to_string("/proc/net/route").ok()?;
    crate::net::default_route(&route)?.1
}

/// A global IPv6 address from `/proc/net/if_inet6` (research R13).
pub(crate) fn global_ipv6() -> Option<Ipv6Addr> {
    let text = std::fs::read_to_string("/proc/net/if_inet6").ok()?;
    crate::net::pick_ipv6(crate::net::parse_if_inet6(&text))
}

/// The IPv4 addresses of the interface named `name`, in `getifaddrs`'s order.
fn interface_ipv4(name: &str) -> Vec<Ipv4Addr> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` fills the pointer with a list freed below with `freeifaddrs`.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        log::debug!("net: getifaddrs failed ({})", io::Error::last_os_error());
        return Vec::new();
    }
    let mut addresses = Vec::new();
    let mut entry = list;
    // SAFETY: the list is valid until `freeifaddrs`; each entry's name is a C string and its
    // address, when not null, a `sockaddr` whose family says its type.
    unsafe {
        while let Some(current) = entry.as_ref() {
            let address = current.ifa_addr;
            if !address.is_null()
                && i32::from((*address).sa_family) == libc::AF_INET
                && CStr::from_ptr(current.ifa_name).to_bytes() == name.as_bytes()
            {
                let v4 = address.cast::<libc::sockaddr_in>().read_unaligned();
                addresses.push(Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr)));
            }
            entry = current.ifa_next;
        }
        libc::freeifaddrs(list);
    }
    addresses
}
