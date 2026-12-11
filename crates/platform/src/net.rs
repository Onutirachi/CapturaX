//! The PC's network side for the live (spec 20261210-141616-direct-link, contracts/platform.md
//! "net"): the server's listening socket (research R6, probe P3).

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
/// and that program gets the IPv4 connections. Another program on the port is `AddrInUse`.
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
}
