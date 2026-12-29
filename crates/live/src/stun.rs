//! The public IPv4 through STUN (research R15, contracts/live.md "stun"): one Binding request
//! (RFC 8489), 20 bytes without attributes, to a well-known server, sent once more while it does not
//! answer, and the mapped address read from its answer. Only when Access is shown or a live starts, and never when the settings give the
//! address (constitution V); the app decides that. Nothing else is sent.

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

/// Asked in turn; the second only when the first gives nothing in [`WAIT`].
pub const SERVERS: [&str; 2] = ["stun.cloudflare.com:3478", "stun.l.google.com:19302"];

/// How long each server has to answer: a second after the last send. The RFC's whole schedule, 7 sends in
/// 39.5 s, is too long for a link being shown.
pub const WAIT: Duration = Duration::from_millis(1500);
/// When a request without an answer is sent again (RFC 8489 §6.2.1: 500 ms recommended).
const RTO: Duration = Duration::from_millis(500);

const MAGIC_COOKIE: u32 = 0x2112_a442;
const BINDING_REQUEST: u16 = 0x0001;
const BINDING_SUCCESS: u16 = 0x0101;
const MAPPED_ADDRESS: u16 = 0x0001;
const XOR_MAPPED_ADDRESS: u16 = 0x0020;
const HEADER: usize = 20;

/// The public IPv4 address as the servers see it: each server asked in turn, [`WAIT`]
/// each; None when none answers with an IPv4 address.
pub fn public_ipv4() -> Option<Ipv4Addr> {
    SERVERS.iter().find_map(|server| {
        let address = server
            .to_socket_addrs()
            .inspect_err(|e| log::debug!("stun: {server}: {e}"))
            .ok()?
            .find(SocketAddr::is_ipv4)?;
        match ask(address, WAIT)?.ip() {
            IpAddr::V4(v4) => Some(v4),
            IpAddr::V6(_) => None,
        }
    })
}

/// One Binding request to `server` from an ephemeral IPv4 port, the same bytes again after [`RTO`]; the
/// mapped address of the first answer that matches the request, to either send, within `wait`. Other
/// datagrams are ignored.
fn ask(server: SocketAddr, wait: Duration) -> Option<SocketAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    let mut transaction = [0u8; 12];
    getrandom::fill(&mut transaction).expect("the OS random source must answer");
    let request = request(transaction);
    if let Err(e) = socket.send_to(&request, server) {
        log::debug!("stun: {server}: {e}");
        return None;
    }
    let start = Instant::now();
    let deadline = start + wait;
    let mut again = Some(start + RTO);
    let mut answer = [0u8; 576];
    loop {
        let now = Instant::now();
        if now >= deadline {
            log::debug!("stun: {server}: no answer");
            return None;
        }
        if again.is_some_and(|at| now >= at) {
            again = None;
            // The first one went out: its answer still counts.
            if let Err(e) = socket.send_to(&request, server) {
                log::debug!("stun: {server}: second send: {e}");
            }
        }
        let until = again.map_or(deadline, |at| at.min(deadline));
        // Never zero, which is not a time to wait.
        let left = until.saturating_duration_since(now).max(Duration::from_millis(1));
        socket.set_read_timeout(Some(left)).ok()?;
        match socket.recv_from(&mut answer) {
            Ok((length, from)) if from == server => {
                if let Some(mapped) = mapped_address(&answer[..length], transaction) {
                    return Some(mapped);
                }
            }
            Ok(_) => {}
            // A socket's timeout is WouldBlock on Linux.
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                ) => {}
            // Windows' ConnectionReset too: no one listens there.
            Err(e) => {
                log::debug!("stun: {server}: {e}");
                return None;
            }
        }
    }
}

/// A Binding request (RFC 8489 §5): type, length 0, the magic cookie, the transaction id.
pub fn request(transaction: [u8; 12]) -> [u8; 20] {
    let mut message = [0u8; HEADER];
    message[0..2].copy_from_slice(&BINDING_REQUEST.to_be_bytes());
    message[4..8].copy_from_slice(&MAGIC_COOKIE.to_be_bytes());
    message[8..20].copy_from_slice(&transaction);
    message
}

/// The mapped address of a Binding success answer to `transaction`: `XOR-MAPPED-ADDRESS`, else
/// `MAPPED-ADDRESS` (older servers). None for anything else: another type, another transaction,
/// no magic cookie, a length that does not match, a truncated attribute.
pub fn mapped_address(answer: &[u8], transaction: [u8; 12]) -> Option<SocketAddr> {
    let header = answer.get(..HEADER)?;
    let kind = u16::from_be_bytes([header[0], header[1]]);
    let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
    if kind != BINDING_SUCCESS
        || header[4..8] != MAGIC_COOKIE.to_be_bytes()
        || header[8..20] != transaction
        || length % 4 != 0
        || answer.len() != HEADER + length
    {
        return None;
    }
    let mut attributes = &answer[HEADER..];
    let mut plain = None;
    while attributes.len() >= 4 {
        let kind = u16::from_be_bytes([attributes[0], attributes[1]]);
        let length = usize::from(u16::from_be_bytes([attributes[2], attributes[3]]));
        let value = attributes.get(4..4 + length)?;
        match kind {
            XOR_MAPPED_ADDRESS => return address(value, Some(&transaction)),
            MAPPED_ADDRESS if plain.is_none() => plain = address(value, None),
            _ => {}
        }
        // Values are padded to a multiple of 4 bytes.
        let next = 4 + length.next_multiple_of(4);
        attributes = attributes.get(next..).unwrap_or_default();
    }
    plain
}

/// An address attribute's value (RFC 8489 §14.1, §14.2): reserved byte, family, port, address;
/// XORed with the magic cookie (and the transaction for IPv6) when `transaction` is given.
fn address(value: &[u8], transaction: Option<&[u8; 12]>) -> Option<SocketAddr> {
    let cookie = MAGIC_COOKIE.to_be_bytes();
    let mut port = u16::from_be_bytes([*value.get(2)?, *value.get(3)?]);
    let mut mask = [0u8; 16];
    if let Some(transaction) = transaction {
        port ^= (MAGIC_COOKIE >> 16) as u16;
        mask[..4].copy_from_slice(&cookie);
        mask[4..].copy_from_slice(transaction);
    }
    match (value[1], value.len()) {
        (0x01, 8) => {
            let bytes: [u8; 4] = std::array::from_fn(|i| value[4 + i] ^ mask[i]);
            Some(SocketAddr::new(Ipv4Addr::from(bytes).into(), port))
        }
        (0x02, 20) => {
            let bytes: [u8; 16] = std::array::from_fn(|i| value[4 + i] ^ mask[i]);
            Some(SocketAddr::new(Ipv6Addr::from(bytes).into(), port))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 5769's sample transaction id.
    const TRANSACTION: [u8; 12] = [0xb7, 0xe7, 0xa7, 0x01, 0xbc, 0x34, 0xd6, 0x86, 0xfa, 0x87, 0xdf, 0xae];

    /// RFC 5769 §2.2: a Binding success answer with an IPv4 `XOR-MAPPED-ADDRESS`, after a padded
    /// `SOFTWARE` and before `MESSAGE-INTEGRITY` and `FINGERPRINT`.
    const ANSWER_IPV4: [u8; 80] = [
        0x01, 0x01, 0x00, 0x3c, 0x21, 0x12, 0xa4, 0x42, 0xb7, 0xe7, 0xa7, 0x01, 0xbc, 0x34, 0xd6, 0x86, 0xfa, 0x87,
        0xdf, 0xae, 0x80, 0x22, 0x00, 0x0b, 0x74, 0x65, 0x73, 0x74, 0x20, 0x76, 0x65, 0x63, 0x74, 0x6f, 0x72, 0x20,
        0x00, 0x20, 0x00, 0x08, 0x00, 0x01, 0xa1, 0x47, 0xe1, 0x12, 0xa6, 0x43, 0x00, 0x08, 0x00, 0x14, 0x2b, 0x91,
        0xf5, 0x99, 0xfd, 0x9e, 0x90, 0xc3, 0x8c, 0x74, 0x89, 0xf9, 0x2a, 0xf9, 0xba, 0x53, 0xf0, 0x6b, 0xe7, 0xd7,
        0x80, 0x28, 0x00, 0x04, 0xc0, 0x7d, 0x4c, 0x96,
    ];

    /// RFC 5769 §2.3: the same with an IPv6 address.
    const ANSWER_IPV6: [u8; 92] = [
        0x01, 0x01, 0x00, 0x48, 0x21, 0x12, 0xa4, 0x42, 0xb7, 0xe7, 0xa7, 0x01, 0xbc, 0x34, 0xd6, 0x86, 0xfa, 0x87,
        0xdf, 0xae, 0x80, 0x22, 0x00, 0x0b, 0x74, 0x65, 0x73, 0x74, 0x20, 0x76, 0x65, 0x63, 0x74, 0x6f, 0x72, 0x20,
        0x00, 0x20, 0x00, 0x14, 0x00, 0x02, 0xa1, 0x47, 0x01, 0x13, 0xa9, 0xfa, 0xa5, 0xd3, 0xf1, 0x79, 0xbc, 0x25,
        0xf4, 0xb5, 0xbe, 0xd2, 0xb9, 0xd9, 0x00, 0x08, 0x00, 0x14, 0xa3, 0x82, 0x95, 0x4e, 0x4b, 0xe6, 0x7b, 0xf1,
        0x17, 0x84, 0xc9, 0x7c, 0x82, 0x92, 0xc2, 0x75, 0xbf, 0xe3, 0xed, 0x41, 0x80, 0x28, 0x00, 0x04, 0xc8, 0xfb,
        0x0b, 0x4c,
    ];

    /// A success answer to `transaction` with the given attributes (type, value).
    fn answer(transaction: [u8; 12], attributes: &[(u16, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (kind, value) in attributes {
            body.extend_from_slice(&kind.to_be_bytes());
            body.extend_from_slice(&(value.len() as u16).to_be_bytes());
            body.extend_from_slice(value);
            body.resize(body.len().next_multiple_of(4), 0);
        }
        let mut message = request(transaction).to_vec();
        message[0..2].copy_from_slice(&BINDING_SUCCESS.to_be_bytes());
        message[2..4].copy_from_slice(&(body.len() as u16).to_be_bytes());
        message.extend(body);
        message
    }

    #[test]
    fn the_request_is_20_bytes_without_attributes() {
        let request = request(TRANSACTION);
        assert_eq!(&request[..8], &[0x00, 0x01, 0x00, 0x00, 0x21, 0x12, 0xa4, 0x42]);
        assert_eq!(request[8..], TRANSACTION);
    }

    #[test]
    fn the_rfc_5769_ipv4_answer() {
        assert_eq!(
            mapped_address(&ANSWER_IPV4, TRANSACTION),
            Some("192.0.2.1:32853".parse().unwrap())
        );
    }

    #[test]
    fn the_rfc_5769_ipv6_answer() {
        assert_eq!(
            mapped_address(&ANSWER_IPV6, TRANSACTION),
            Some("[2001:db8:1234:5678:11:2233:4455:6677]:32853".parse().unwrap())
        );
    }

    #[test]
    fn mapped_address_is_read_when_there_is_no_xor_one() {
        let plain = [0x00, 0x01, 0x1f, 0x90, 203, 0, 113, 7];
        let message = answer(TRANSACTION, &[(0x8022, b"old"), (MAPPED_ADDRESS, &plain)]);
        assert_eq!(
            mapped_address(&message, TRANSACTION),
            Some("203.0.113.7:8080".parse().unwrap())
        );
    }

    #[test]
    fn the_xor_address_wins_over_the_plain_one() {
        let plain = [0x00, 0x01, 0x1f, 0x90, 203, 0, 113, 7];
        let xor = &ANSWER_IPV4[40..48];
        let message = answer(TRANSACTION, &[(MAPPED_ADDRESS, &plain), (XOR_MAPPED_ADDRESS, xor)]);
        assert_eq!(
            mapped_address(&message, TRANSACTION),
            Some("192.0.2.1:32853".parse().unwrap())
        );
    }

    #[test]
    fn answers_that_are_not_ours_are_refused() {
        // Another transaction.
        let mut other = TRANSACTION;
        other[11] ^= 1;
        assert_eq!(mapped_address(&ANSWER_IPV4, other), None);
        // An error answer (0x0111), a request, no magic cookie.
        for (at, byte) in [(1, 0x11), (0, 0x00), (4, 0x00)] {
            let mut message = ANSWER_IPV4;
            message[at] = byte;
            assert_eq!(mapped_address(&message, TRANSACTION), None, "byte {at}");
        }
        // Truncated, too long, a length past the end, a header only.
        assert_eq!(mapped_address(&ANSWER_IPV4[..79], TRANSACTION), None);
        let mut longer = ANSWER_IPV4.to_vec();
        longer.extend([0; 4]);
        assert_eq!(mapped_address(&longer, TRANSACTION), None);
        assert_eq!(mapped_address(&ANSWER_IPV4[..12], TRANSACTION), None);
        assert_eq!(mapped_address(&answer(TRANSACTION, &[]), TRANSACTION), None);
    }

    #[test]
    fn a_broken_attribute_gives_nothing() {
        // An attribute that claims more bytes than the message has.
        let mut message = answer(TRANSACTION, &[(0x8022, &[0; 4])]);
        message[22..24].copy_from_slice(&40u16.to_be_bytes());
        assert_eq!(mapped_address(&message, TRANSACTION), None);
        // An unknown family, a short value.
        let bad_family = [0x00, 0x03, 0xa1, 0x47, 0xe1, 0x12, 0xa6, 0x43];
        let short = [0x00, 0x01, 0xa1, 0x47, 0xe1, 0x12];
        for value in [&bad_family[..], &short[..]] {
            let message = answer(TRANSACTION, &[(XOR_MAPPED_ADDRESS, value)]);
            assert_eq!(mapped_address(&message, TRANSACTION), None);
        }
    }

    /// A STUN server on loopback that answers each request with `mapped`, after `junk` (a datagram
    /// that is not an answer) when given.
    fn fake_server(mapped: SocketAddr, junk: bool) -> SocketAddr {
        slow_server(mapped, junk, 0, Duration::ZERO)
    }

    /// The same, `lost` requests dropped first, all with the same bytes, and the answer `late`.
    fn slow_server(mapped: SocketAddr, junk: bool, lost: usize, late: Duration) -> SocketAddr {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 64];
            let (length, from) = socket.recv_from(&mut buffer).unwrap();
            assert_eq!(length, 20);
            for _ in 0..lost {
                let first = buffer;
                assert_eq!(socket.recv_from(&mut buffer).unwrap(), (20, from));
                assert_eq!(buffer, first);
            }
            std::thread::sleep(late);
            let transaction: [u8; 12] = buffer[8..20].try_into().unwrap();
            if junk {
                socket.send_to(b"not stun", from).unwrap();
                let mut other = transaction;
                other[0] ^= 0xff;
                let stale = answer(other, &[(MAPPED_ADDRESS, &[0, 1, 0, 1, 10, 0, 0, 1])]);
                socket.send_to(&stale, from).unwrap();
            }
            let IpAddr::V4(ip) = mapped.ip() else { unreachable!() };
            let mut value = vec![0x00, 0x01];
            value.extend((mapped.port() ^ 0x2112).to_be_bytes());
            value.extend(ip.octets().iter().zip(MAGIC_COOKIE.to_be_bytes()).map(|(a, b)| a ^ b));
            socket
                .send_to(&answer(transaction, &[(XOR_MAPPED_ADDRESS, &value)]), from)
                .unwrap();
        });
        address
    }

    #[test]
    fn asking_a_server_gives_the_mapped_address() {
        let mapped: SocketAddr = "198.51.100.20:40000".parse().unwrap();
        assert_eq!(ask(fake_server(mapped, false), WAIT), Some(mapped));
        // Stray datagrams and an answer to another request are skipped.
        assert_eq!(ask(fake_server(mapped, true), WAIT), Some(mapped));
    }

    #[test]
    fn one_lost_message_does_not_lose_the_address() {
        let mapped: SocketAddr = "198.51.100.20:40000".parse().unwrap();
        let started = Instant::now();
        assert_eq!(ask(slow_server(mapped, false, 1, Duration::ZERO), WAIT), Some(mapped));
        assert!(started.elapsed() >= RTO);
        // An answer to the first send that comes after the second.
        let late = Duration::from_millis(700);
        assert_eq!(ask(slow_server(mapped, false, 0, late), WAIT), Some(mapped));
    }

    #[test]
    fn a_silent_server_is_sent_two_requests() {
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        let started = Instant::now();
        assert_eq!(ask(silent.local_addr().unwrap(), WAIT), None);
        let took = started.elapsed();
        assert!(took >= WAIT && took < WAIT + Duration::from_millis(400), "{took:?}");
        silent.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let mut buffer = [0u8; 64];
        assert!((0..2).all(|_| silent.recv_from(&mut buffer).is_ok()));
        assert!(silent.recv_from(&mut buffer).is_err(), "a third request");
    }

    #[test]
    fn a_silent_server_gives_nothing_after_the_wait() {
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        let started = Instant::now();
        assert_eq!(ask(silent.local_addr().unwrap(), Duration::from_millis(200)), None);
        let took = started.elapsed();
        assert!(
            took >= Duration::from_millis(190) && took < Duration::from_millis(600),
            "{took:?}"
        );
    }

    /// The real servers (sends a request to each, on the network): run by hand with
    /// `--ignored`. Each must answer with an IPv4 address within the wait.
    #[test]
    #[ignore = "asks the public STUN servers"]
    fn the_public_servers_answer() {
        for server in SERVERS {
            let address = server.to_socket_addrs().unwrap().find(SocketAddr::is_ipv4).unwrap();
            let started = Instant::now();
            let mapped = ask(address, WAIT);
            eprintln!("{server}: answered {} in {:?}", mapped.is_some(), started.elapsed());
            assert!(mapped.is_some_and(|m| m.is_ipv4()), "{server}");
        }
        assert!(public_ipv4().is_some());
    }
}
