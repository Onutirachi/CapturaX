//! The live server's socket and the PC's addresses on Windows (research R6, R13, probe P3).

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::windows::io::AsRawSocket;

use socket2::Socket;
use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetBestRoute2,
    IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH, IP_ADAPTER_UNICAST_ADDRESS_LH, MIB_IPFORWARD_ROW2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{
    ADDRESS_FAMILY, AF_INET, AF_INET6, IpDadStatePreferred, IpSuffixOriginRandom, SO_EXCLUSIVEADDRUSE, SOCKADDR_IN,
    SOCKADDR_IN6, SOCKADDR_INET, SOCKET, SOL_SOCKET, setsockopt,
};

/// `SO_EXCLUSIVEADDRUSE`, before `bind`: the bind then fails with `AddrInUse` when any other
/// socket holds the port, whatever address it took.
pub(crate) fn make_exclusive(socket: &Socket) -> io::Result<()> {
    let on: i32 = 1;
    // SAFETY: the socket is open for the call; the value is a local `i32` of the given length.
    let result = unsafe {
        setsockopt(
            socket.as_raw_socket() as SOCKET,
            SOL_SOCKET,
            SO_EXCLUSIVEADDRUSE,
            (&raw const on).cast(),
            size_of::<i32>() as i32,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The default route interface's IPv4 address (research R13): `GetBestRoute2` to `0.0.0.0`, then
/// that interface's unicast addresses.
pub(crate) fn local_ipv4() -> Option<Ipv4Addr> {
    let interface = default_route()?.InterfaceIndex;
    let mut addresses = Vec::new();
    for_each_unicast(AF_INET, |adapter, unicast| {
        // SAFETY: the adapter is a live entry of the list `for_each_unicast` holds.
        if unsafe { adapter.Anonymous1.Anonymous.IfIndex } != interface {
            return;
        }
        if let Some(IpAddr::V4(address)) = socket_address(unicast) {
            addresses.push(address);
        }
    });
    crate::net::pick_ipv4(addresses)
}

/// The default route's router: the next hop `GetBestRoute2` gives.
pub(crate) fn default_gateway() -> Option<Ipv4Addr> {
    let route = default_route()?;
    // SAFETY: the route was asked for an IPv4 destination, so its next hop is an IPv4 address; every
    // bit pattern is a valid one.
    let address = unsafe { route.NextHop.Ipv4.sin_addr.S_un.S_addr };
    crate::net::next_hop(Ipv4Addr::from(u32::from_be(address)))
}

/// A global IPv6 address of an interface that is up and not a tunnel (research R13).
pub(crate) fn global_ipv6() -> Option<Ipv6Addr> {
    let mut entries = Vec::new();
    for_each_unicast(AF_INET6, |adapter, unicast| {
        if adapter.OperStatus != IfOperStatusUp || adapter.IfType == IF_TYPE_TUNNEL {
            return;
        }
        if let Some(IpAddr::V6(address)) = socket_address(unicast) {
            entries.push(crate::net::windows_ipv6_entry(
                address,
                unicast.SuffixOrigin == IpSuffixOriginRandom,
                unicast.DadState == IpDadStatePreferred,
                unicast.PreferredLifetime,
            ));
        }
    });
    crate::net::pick_ipv6(entries)
}

/// The IPv4 default route. A route lookup: nothing is sent.
fn default_route() -> Option<MIB_IPFORWARD_ROW2> {
    let mut destination = SOCKADDR_INET::default();
    destination.si_family = AF_INET;
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    // SAFETY: every pointer is to a local of the right type, alive for the call; no LUID and no
    // source address are given (null), as the function allows.
    let result = unsafe {
        GetBestRoute2(
            std::ptr::null(),
            0,
            std::ptr::null(),
            &destination,
            0,
            &mut route,
            &mut source,
        )
    };
    if result != NO_ERROR {
        log::debug!("net: no IPv4 default route ({result})");
        return None;
    }
    Some(route)
}

/// Calls `each` with every unicast address of `family` of every adapter (`GetAdaptersAddresses`).
fn for_each_unicast(
    family: ADDRESS_FAMILY,
    mut each: impl FnMut(&IP_ADAPTER_ADDRESSES_LH, &IP_ADAPTER_UNICAST_ADDRESS_LH),
) {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    // u64 words: the list's structures need 8-byte alignment.
    let mut buffer: Vec<u64> = vec![0; 16 * 1024 / 8];
    let mut result = ERROR_BUFFER_OVERFLOW;
    for _ in 0..3 {
        let mut size = (buffer.len() * 8) as u32;
        // SAFETY: the buffer holds `size` writable bytes, aligned for the list's structures.
        result = unsafe {
            GetAdaptersAddresses(
                u32::from(family),
                flags,
                std::ptr::null(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if result != ERROR_BUFFER_OVERFLOW {
            break;
        }
        // The list grew between the calls: take what it asks for.
        buffer = vec![0; (size as usize).div_ceil(8)];
    }
    if result != NO_ERROR {
        log::debug!("net: GetAdaptersAddresses failed ({result})");
        return;
    }
    let mut adapter = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: on success the buffer starts with a linked list of adapters whose pointers (next
    // adapter, unicast list) point inside the buffer, which outlives this walk.
    unsafe {
        while let Some(current) = adapter.as_ref() {
            let mut unicast = current.FirstUnicastAddress.cast_const();
            while let Some(address) = unicast.as_ref() {
                each(current, address);
                unicast = address.Next.cast_const();
            }
            adapter = current.Next.cast_const();
        }
    }
}

/// The IP address a `SOCKET_ADDRESS` of the list points to.
fn socket_address(unicast: &IP_ADAPTER_UNICAST_ADDRESS_LH) -> Option<IpAddr> {
    let pointer = unicast.Address.lpSockaddr;
    // SAFETY: the system fills `lpSockaddr` with a socket address of `iSockaddrLength` bytes, inside
    // the list's buffer; the family field says which structure it is, and the length is checked
    // before the larger structure is read.
    unsafe {
        let family = pointer.as_ref()?.sa_family;
        let length = usize::try_from(unicast.Address.iSockaddrLength).ok()?;
        if family == AF_INET && length >= size_of::<SOCKADDR_IN>() {
            let v4 = pointer.cast::<SOCKADDR_IN>().read_unaligned();
            Some(IpAddr::V4(Ipv4Addr::from(u32::from_be(v4.sin_addr.S_un.S_addr))))
        } else if family == AF_INET6 && length >= size_of::<SOCKADDR_IN6>() {
            let v6 = pointer.cast::<SOCKADDR_IN6>().read_unaligned();
            Some(IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.u.Byte)))
        } else {
            None
        }
    }
}
