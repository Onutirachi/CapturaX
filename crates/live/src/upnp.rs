//! A small UPnP IGD client (research R14, contracts/live.md "upnp"): first the exchanges with the
//! router, then the pure messages (the SSDP search and its answer, the services in a router's
//! description, and the SOAP requests, answers and faults of the few actions the live needs).
//!
//! Every exchange is logged with its action, HTTP status and UPnP error code, never more.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use socket2::SockRef;

use crate::links::is_public;

/// Where the SSDP search goes.
pub const SSDP: (Ipv4Addr, u16) = (Ipv4Addr::new(239, 255, 255, 250), 1900);

/// The router devices searched for, one `M-SEARCH` each.
pub const GATEWAYS: [&str; 2] = [
    "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
    "urn:schemas-upnp-org:device:InternetGatewayDevice:2",
];

/// How long the router keeps an opening that is not renewed, in seconds.
pub const LEASE: u32 = 3600;

/// `NoSuchEntryInArray`: the port has no mapping.
pub const NO_SUCH_ENTRY: u16 = 714;
/// `OnlyPermanentLeasesSupported`: the mapping is asked again with lease 0.
pub const ONLY_PERMANENT_LEASES: u16 = 725;
/// `InvalidArgs`: what some routers (TP-Link ER605, ARRIS NVG578LX) answer to a lease instead of 725;
/// asked again the same way, as Tailscale does (its issues 7377 and 15223).
const INVALID_ARGS: u16 = 402;
/// `NoSuchEntry`: the router does not have the pinhole.
pub const NO_SUCH_PINHOLE: u16 = 704;
/// `Action not authorized`: for a pinhole, it is another address's (miniupnpd's `PinholeVerification`).
pub const NOT_AUTHORIZED: u16 = 606;
/// `ConflictInMappingEntry`: the port is mapped to another host.
const CONFLICT: u16 = 718;

/// The services that map IPv4 ports, the preferred ones first. The Livebox announces a
/// `WANPPPConnection:2`, which the standard does not have.
const CONNECTIONS: [&[&str]; 2] = [
    &[
        "urn:schemas-upnp-org:service:WANIPConnection:1",
        "urn:schemas-upnp-org:service:WANIPConnection:2",
    ],
    &[
        "urn:schemas-upnp-org:service:WANPPPConnection:1",
        "urn:schemas-upnp-org:service:WANPPPConnection:2",
    ],
];
const FIREWALLS: &[&str] = &["urn:schemas-upnp-org:service:WANIPv6FirewallControl:1"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpnpError {
    /// No router answered.
    NoAnswer,
    /// The router refused, with its UPnP error code.
    Refused(u16),
    /// The port is mapped to another host.
    Conflict,
    /// The router has no service for it; most have none for the IPv6 firewall.
    Unsupported,
    /// The exchange failed, or its answer could not be read.
    Network(String),
}

impl UpnpError {
    fn from_code(code: u16) -> Self {
        match code {
            CONFLICT => Self::Conflict,
            code => Self::Refused(code),
        }
    }
}

impl From<io::Error> for UpnpError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            // A socket's timeout is WouldBlock on Linux.
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Self::NoAnswer,
            _ => Self::Network(error.to_string()),
        }
    }
}

/// How long one HTTP exchange may take: some routers answer only after a second (Tailscale gives the
/// description 3 s for the NETGEAR RS700; miniupnpc 3 s to connect).
const EXCHANGE: Duration = Duration::from_secs(3);
/// When the search goes out again: a datagram may be lost.
const SEARCH_AGAIN: Duration = Duration::from_millis(300);
/// The most descriptions read in one search.
const MAX_DESCRIPTIONS: usize = 16;
/// The longest answer read; the saved descriptions are far smaller.
const MAX_ANSWER: usize = 256 * 1024;
const MAX_HEADERS: usize = 64;

/// A router that answers UPnP. Its calls block, at most 3 s for each request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Router(Services);

/// What the router opened for the live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// An IPv4 mapping of `port` to the same port of `client`.
    Port { port: u16, client: Ipv4Addr },
    /// An IPv6 pinhole to `client`, with the id the router gave it.
    Pinhole { id: u16, client: Ipv6Addr },
}

/// The router to ask, on the network of `local` (the default route's IPv4): `gateway`, the default
/// route's own, when it answers and can map ports; else the best of the others that answered within
/// `wait` (contracts/router.md "Choice").
pub fn discover(local: Ipv4Addr, gateway: Option<Ipv4Addr>, wait: Duration) -> Result<Router, UpnpError> {
    discover_at(SocketAddrV4::new(SSDP.0, SSDP.1), local, gateway, wait)
}

/// [`discover`] with the search sent to `ssdp`: the tests' fake router.
pub fn discover_at(
    ssdp: SocketAddrV4,
    local: Ipv4Addr,
    gateway: Option<Ipv4Addr>,
    wait: Duration,
) -> Result<Router, UpnpError> {
    let found = search_routers(ssdp, local, gateway, Instant::now() + wait).and_then(best);
    match &found {
        Ok(Router(services)) => {
            let kind = |service: &Option<Service>| service.as_ref().map_or("none", |s| s.kind);
            log::info!(
                "upnp: router found: {}, IPv6 firewall {}",
                kind(&services.connection),
                kind(&services.firewall)
            );
        }
        Err(e) => log::info!("upnp: no router: {e:?}"),
    }
    found
}

/// What the search's threads tell it.
enum Heard {
    /// Where a router's description is.
    Answer(String),
    /// What a description gave: a router that can map ports, if it is one, and whether it is the default gateway.
    Described(Option<Router>, bool),
}

/// The routers that can map ports, in the order they answered; the default gateway alone, at once,
/// when it is one of them. Answers are taken until `deadline`; the descriptions they gave are waited for.
fn search_routers(
    ssdp: SocketAddrV4,
    local: Ipv4Addr,
    gateway: Option<Ipv4Addr>,
    deadline: Instant,
) -> Result<Vec<Router>, UpnpError> {
    let socket = UdpSocket::bind((local, 0))?;
    // The bound address alone does not choose the interface of a multicast on Windows.
    SockRef::from(&socket).set_multicast_if_v4(&local)?;
    let asked = asked(ssdp, gateway);
    let send = || send_round(&socket, &asked);
    send()?;
    let mut again = Some(Instant::now() + SEARCH_AGAIN);

    let (tell, heard) = channel();
    let answers = (socket.try_clone()?, tell.clone());
    spawn(move || read_answers(&answers.0, &answers.1, deadline))?;
    // A router answers each search, often with the same description.
    let mut read: Vec<String> = Vec::new();
    let mut routers = Vec::new();
    let mut reading = 0;
    loop {
        if again.is_some_and(|at| Instant::now() >= at) {
            again = None;
            // The first one went out: its answers still count.
            if let Err(e) = send() {
                log::info!("upnp: second search: {e}");
            }
        }
        let news = match left(again.map_or(deadline, |at| at.min(deadline))) {
            Ok(left) => heard.recv_timeout(left).ok(),
            Err(_) if Instant::now() < deadline => continue,
            // Each ends by itself: its exchanges have their own limit.
            Err(_) if reading > 0 => heard.recv().ok(),
            Err(_) => break,
        };
        match news {
            Some(Heard::Answer(url)) if read.len() < MAX_DESCRIPTIONS && !read.contains(&url) => {
                read.push(url.clone());
                let tell = tell.clone();
                // Each on its own: a device that hangs must not hide the router.
                spawn(move || {
                    let is_gateway = gateway.is_some_and(|gateway| host(&url) == Some(gateway));
                    // Not read any more once the search is over.
                    let _ = tell.send(Heard::Described(describe(&url), is_gateway));
                })?;
                reading += 1;
            }
            Some(Heard::Described(Some(router), true)) => return Ok(vec![router]),
            Some(Heard::Described(router, _)) => {
                reading -= 1;
                routers.extend(router);
            }
            Some(Heard::Answer(_)) | None => {}
        }
    }
    Ok(routers)
}

/// Whom each round of the search asks, in order: the default gateway, on the search's port, then `ssdp`. A
/// firewall that lets in only the answers of who was asked then lets the router's in, as in Tailscale's
/// `sendUPnPDiscoveryPacket`; UPnP 1.1 has devices listen there. A gateway on the internet is not
/// asked (constitution V).
pub fn asked(ssdp: SocketAddrV4, gateway: Option<Ipv4Addr>) -> Vec<SocketAddrV4> {
    let gateway = gateway.filter(|gateway| is_local(*gateway));
    let gateway = gateway.map(|gateway| SocketAddrV4::new(gateway, ssdp.port()));
    gateway.into_iter().chain([ssdp]).collect()
}

/// Sends one round of the search; an error only when nothing went out.
fn send_round(socket: &UdpSocket, asked: &[SocketAddrV4]) -> io::Result<()> {
    let mut sent = false;
    let mut failed = None;
    for address in asked {
        for target in GATEWAYS {
            match socket.send_to(search(target).as_bytes(), address) {
                Ok(_) => sent = true,
                Err(e) => failed = Some(e),
            }
        }
    }
    match failed {
        Some(e) if !sent => Err(e),
        Some(e) => {
            log::info!("upnp: a search did not go out: {e}");
            Ok(())
        }
        None => Ok(()),
    }
}

fn spawn(run: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().name("upnp".into()).spawn(run).map(drop)
}

/// Tells the search every router's answer until `deadline`, or until the search is over.
fn read_answers(socket: &UdpSocket, tell: &Sender<Heard>, deadline: Instant) {
    // Any datagram fits: Windows makes one that does not an error.
    let mut datagram = vec![0; 65536];
    while let Ok(left) = left(deadline) {
        if socket.set_read_timeout(Some(left)).is_err() {
            return;
        }
        match socket.recv_from(&mut datagram) {
            Ok((length, _)) => {
                if let Some(url) = location(&datagram[..length])
                    && tell.send(Heard::Answer(url)).is_err()
                {
                    return;
                }
            }
            // Windows reports here that no one listens where the search went.
            Err(e) if matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::Interrupted) => {}
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
            Err(e) => {
                log::info!("upnp: search: {e}");
                return;
            }
        }
    }
}

/// The router whose description is at `url`, when it can map ports: through the best of its services for it, as a
/// router may list one for each kind of connection and use only one.
fn describe(url: &str) -> Option<Router> {
    let request = |host: &str, path: &str| format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    let (status, description) = exchange(url, request, Instant::now() + EXCHANGE)
        .inspect_err(|e| log::info!("upnp: description: {e:?}"))
        .ok()?;
    log::info!("upnp: description: HTTP {status}");
    let firewall = services(&description, url).firewall;
    let ways = connections(&description, url).into_iter().map(|connection| {
        Router(Services {
            connection: Some(connection),
            firewall: firewall.clone(),
        })
    });
    best(ways.collect()).ok()
}

/// The best of `routers`, or of one's services: connected with a public address, then connected, then any; the first to
/// answer among equals. They are asked side by side, and only when there is a choice.
fn best(mut routers: Vec<Router>) -> Result<Router, UpnpError> {
    if routers.len() > 1 {
        log::info!("upnp: {} ways to the internet to choose from", routers.len());
        let ranks: Vec<u8> = thread::scope(|scope| {
            let asked: Vec<_> = routers.iter().map(|router| scope.spawn(|| rank(router))).collect();
            asked.into_iter().map(|rank| rank.join().unwrap_or(u8::MAX)).collect()
        });
        let first = (0..routers.len()).min_by_key(|&at| ranks[at]).unwrap_or_default();
        routers.swap(0, first);
    }
    routers.into_iter().next().ok_or(UpnpError::NoAnswer)
}

/// A router's place in the choice, the lowest first. One that does not tell is as one not connected.
fn rank(router: &Router) -> u8 {
    match router.connected() {
        Ok(true) if router.external_ipv4().is_ok_and(is_public) => 0,
        Ok(true) => 1,
        _ => 2,
    }
}

/// The router of an opening saved by an earlier run (FR-016), from the service that made it: it
/// serves only openings of that kind. None for a service type the live does not use.
pub fn router_at(service: &str, control_url: &str) -> Option<Router> {
    let known = |kinds: &[&'static str]| {
        let kind = kinds.iter().copied().find(|kind| *kind == service)?;
        let control_url = http_url(control_url)?;
        Some(Service { kind, control_url })
    };
    let services = Services {
        connection: CONNECTIONS.iter().find_map(|kinds| known(kinds)),
        firewall: known(FIREWALLS),
    };
    (services != Services::default()).then_some(Router(services))
}

impl Router {
    /// The router's internet address; `0.0.0.0` from some while that side is down.
    pub fn external_ipv4(&self) -> Result<Ipv4Addr, UpnpError> {
        let answer = call(&self.0.connection, Action::GetExternalIpAddress)?;
        external_address(&answer).ok_or_else(unreadable)
    }

    /// Whether the router's internet side is connected.
    pub fn connected(&self) -> Result<bool, UpnpError> {
        let answer = call(&self.0.connection, Action::GetStatusInfo)?;
        is_connected(&answer).ok_or_else(unreadable)
    }

    /// Whether the IPv6 firewall is on; off, everything comes in and no pinhole is needed.
    pub fn firewall_enabled(&self) -> Result<bool, UpnpError> {
        let answer = call(&self.0.firewall, Action::GetFirewallStatus)?;
        firewall_state(&answer).ok_or_else(unreadable)
    }

    /// Who has `port` (TCP): the PC and its port that it is mapped to, if any.
    pub fn mapping(&self, port: u16) -> Result<Option<SocketAddrV4>, UpnpError> {
        match call(&self.0.connection, Action::GetSpecificPortMappingEntry { port }) {
            Ok(answer) => mapped_client(&answer).map(Some).ok_or_else(unreadable),
            Err(UpnpError::Refused(NO_SUCH_ENTRY)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Maps `port` (TCP) to the same port of `client` for [`LEASE`], or until removed on a router
    /// that has no leases.
    pub fn add_mapping(&self, port: u16, client: Ipv4Addr) -> Result<Opening, UpnpError> {
        let add = |lease| call(&self.0.connection, Action::AddPortMapping { port, client, lease });
        match add(LEASE) {
            Err(UpnpError::Refused(ONLY_PERMANENT_LEASES | INVALID_ARGS)) => add(0),
            result => result,
        }?;
        Ok(Opening::Port { port, client })
    }

    /// Lets any host on the internet reach `port` (TCP) of `client` for [`LEASE`].
    pub fn add_pinhole(&self, client: Ipv6Addr, port: u16) -> Result<Opening, UpnpError> {
        let lease = LEASE;
        let answer = call(&self.0.firewall, Action::AddPinhole { client, port, lease })?;
        let id = pinhole_id(&answer).ok_or_else(unreadable)?;
        Ok(Opening::Pinhole { id, client })
    }

    /// Starts the lease of `opening` again. A mapping is made again, which also brings it back on a
    /// router that restarted.
    pub fn renew(&self, opening: &Opening) -> Result<(), UpnpError> {
        match *opening {
            Opening::Port { port, client } => self.add_mapping(port, client).map(drop),
            Opening::Pinhole { id, .. } => call(&self.0.firewall, Action::UpdatePinhole { id, lease: LEASE }).map(drop),
        }
    }

    /// Closes `opening`; a pinhole the router no longer has counts as closed. A port answered with
    /// [`NO_SUCH_ENTRY`] is the caller's to judge: miniupnpd in secure mode says so too of one mapped to
    /// another address than the asker's (`DeletePortMapping` in upnpsoap.c, without `IGD_V2`).
    pub fn remove(&self, opening: &Opening) -> Result<(), UpnpError> {
        let result = match *opening {
            Opening::Port { port, .. } => call(&self.0.connection, Action::DeletePortMapping { port }),
            Opening::Pinhole { id, .. } => call(&self.0.firewall, Action::DeletePinhole { id }),
        };
        match result {
            Err(UpnpError::Refused(NO_SUCH_PINHOLE)) => Ok(()),
            result => result.map(drop),
        }
    }

    /// The service that made `opening`, to be saved with it for [`router_at`].
    pub fn service(&self, opening: &Opening) -> Option<&Service> {
        match opening {
            Opening::Port { .. } => self.0.connection.as_ref(),
            Opening::Pinhole { .. } => self.0.firewall.as_ref(),
        }
    }
}

fn unreadable() -> UpnpError {
    UpnpError::Network("the answer lacks its value".to_owned())
}

/// One SOAP exchange: the answer's body when the router did what was asked.
fn call(service: &Option<Service>, action: Action) -> Result<String, UpnpError> {
    let Service { kind, control_url } = service.as_ref().ok_or(UpnpError::Unsupported)?;
    let (name, header, body) = (action.name(), action.header(kind), action.body(kind));
    let request = |host: &str, path: &str| {
        format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: text/xml; charset=\"utf-8\"\r\n\
             SOAPAction: {header}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    };
    let (status, answer) =
        exchange(control_url, request, Instant::now() + EXCHANGE).inspect_err(|e| log::info!("upnp: {name}: {e:?}"))?;
    match fault(&answer) {
        Some(code) => log::info!("upnp: {name}: HTTP {status}, error {code}"),
        None => log::info!("upnp: {name}: HTTP {status}"),
    }
    accepted(status, &answer).map(|()| answer)
}

/// Sends the request built from the URL's host and path, and reads the answer's status and body.
fn exchange(url: &str, request: impl Fn(&str, &str) -> String, deadline: Instant) -> Result<(u16, String), UpnpError> {
    let (address, host, path) =
        target(url).ok_or_else(|| UpnpError::Network("not an address of the local network".to_owned()))?;
    let mut stream = TcpStream::connect_timeout(&address, left(deadline)?)?;
    stream.set_write_timeout(Some(left(deadline)?))?;
    // In one write: some routers do not wait for a second segment.
    stream.write_all(request(host, &path).as_bytes())?;

    let mut answer = Vec::new();
    let mut part = [0; 8192];
    loop {
        stream.set_read_timeout(Some(left(deadline)?))?;
        let ended = match stream.read(&mut part) {
            Ok(length) => {
                answer.extend_from_slice(&part[..length]);
                length == 0
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => false,
            // Some routers close with a reset after the whole answer.
            Err(e) if e.kind() == ErrorKind::ConnectionReset && !answer.is_empty() => true,
            Err(e) => return Err(e.into()),
        };
        if let Some(answer) = read_answer(&answer, ended)? {
            return Ok(answer);
        }
        if answer.len() > MAX_ANSWER {
            return Err(UpnpError::Network("the answer is too long".to_owned()));
        }
    }
}

/// The time left until `deadline`, never zero (a socket takes no zero timeout).
fn left(deadline: Instant) -> Result<Duration, UpnpError> {
    let left = deadline.saturating_duration_since(Instant::now());
    (!left.is_zero()).then_some(left).ok_or(UpnpError::NoAnswer)
}

/// The local address that a request for `url` goes to.
pub fn host(url: &str) -> Option<Ipv4Addr> {
    match target(url)?.0 {
        SocketAddr::V4(address) => Some(*address.ip()),
        SocketAddr::V6(_) => None,
    }
}

/// Where a request for `url` goes: the address, the `Host` and the path. None unless it is an IPv4
/// address of the local network: no answer or saved URL can send a request to the internet
/// (constitution V).
fn target(url: &str) -> Option<(SocketAddr, &str, String)> {
    let url = url.split('#').next()?.get(7..)?;
    let (host, path) = url.split_at(url.find(['/', '?']).unwrap_or(url.len()));
    let (ip, port) = match host.split_once(':') {
        Some((ip, port)) => (ip, port.parse().ok()?),
        None => (host, 80),
    };
    let ip: Ipv4Addr = ip.parse().ok()?;
    let path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    is_local(ip).then_some((SocketAddr::from((ip, port)), host, path))
}

/// An address of the local network, or of this PC.
fn is_local(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_loopback()
}

/// The status and body of the HTTP answer in `bytes`; None while more is to come. Once the
/// connection `ended`, a body shorter than announced is taken as it is.
fn read_answer(bytes: &[u8], ended: bool) -> Result<Option<(u16, String)>, UpnpError> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut head = httparse::Response::new(&mut headers);
    let parsed = httparse::ParserConfig::default()
        .allow_spaces_after_header_name_in_responses(true)
        .ignore_invalid_headers_in_responses(true)
        .parse_response(&mut head, bytes);
    let length = match parsed {
        Ok(httparse::Status::Complete(length)) => length,
        Ok(httparse::Status::Partial) if !ended => return Ok(None),
        _ => return Err(UpnpError::Network("the answer is not HTTP".to_owned())),
    };
    let header = |name: &str| {
        let header = head.headers.iter().find(|h| h.name.eq_ignore_ascii_case(name))?;
        std::str::from_utf8(header.value).ok().map(str::trim)
    };
    let body = &bytes[length..];
    let (body, complete) = if header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        unchunk(body)
    } else {
        let length = header("content-length").and_then(|v| v.parse::<usize>().ok());
        let end = length.map_or(body.len(), |length| length.min(body.len()));
        (body[..end].to_vec(), length == Some(end))
    };
    let status = head.code.unwrap_or_default();
    Ok((complete || ended).then(|| (status, String::from_utf8_lossy(&body).into_owned())))
}

/// A chunked body's content so far, and whether its last chunk came.
fn unchunk(mut body: &[u8]) -> (Vec<u8>, bool) {
    let mut content = Vec::new();
    while let Ok(httparse::Status::Complete((start, size))) = httparse::parse_chunk_size(body) {
        if size == 0 {
            return (content, true);
        }
        let rest = &body[start..];
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        content.extend_from_slice(&rest[..size.min(rest.len())]);
        // The line end after the chunk.
        let Some(next) = size.checked_add(2).and_then(|next| rest.get(next..)) else {
            break;
        };
        body = next;
    }
    (content, false)
}

/// The SSDP search for `target` (one of [`GATEWAYS`]); devices answer within 1 s.
pub fn search(target: &str) -> String {
    format!(
        "M-SEARCH * HTTP/1.1\r\nHOST: {}:{}\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: {target}\r\n\r\n",
        SSDP.0, SSDP.1
    )
}

/// The description's address in a router's answer to [`search`]. None for anything else: another
/// kind of device, a notification, an address that is not plain HTTP.
pub fn location(answer: &[u8]) -> Option<String> {
    let answer = String::from_utf8_lossy(answer);
    let mut lines = answer.lines();
    let mut status = lines.next()?.split_whitespace();
    if !status.next()?.starts_with("HTTP/1.") || status.next()? != "200" {
        return None;
    }
    let (mut location, mut gateway) = (None, false);
    for (name, value) in lines.take_while(|l| !l.is_empty()).filter_map(|l| l.split_once(':')) {
        let value = value.trim();
        if name.eq_ignore_ascii_case("location") {
            location = http_url(value);
        } else if name.eq_ignore_ascii_case("st") {
            gateway = GATEWAYS.contains(&value);
        }
    }
    location.filter(|_| gateway)
}

/// A service of the router: what its SOAP requests name and where they go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub kind: &'static str,
    pub control_url: String,
}

/// The services of a router's description that the live uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Services {
    /// Maps IPv4 ports: `WANIPConnection`, else `WANPPPConnection`.
    pub connection: Option<Service>,
    /// Opens IPv6 pinholes: `WANIPv6FirewallControl`.
    pub firewall: Option<Service>,
}

/// Finds the services in the `description` read from `location`. Control URLs are resolved against
/// its `URLBase` when it has one, else against `location`.
pub fn services(description: &str, location: &str) -> Services {
    let firewall = listed(description, location)
        .into_iter()
        .find_map(|(kind, control_url)| known(FIREWALLS, &kind, control_url));
    Services {
        connection: connections(description, location).into_iter().next(),
        firewall,
    }
}

/// Every service of the `description` that maps IPv4 ports, the preferred kinds first; one for each control URL,
/// as a router may list two versions of the same one.
fn connections(description: &str, location: &str) -> Vec<Service> {
    let listed = listed(description, location);
    let mut found: Vec<Service> = Vec::new();
    for kinds in CONNECTIONS {
        for (kind, url) in &listed {
            if let Some(service) = known(kinds, kind, url.clone())
                && found.iter().all(|other| other.control_url != service.control_url)
            {
                found.push(service);
            }
        }
    }
    found
}

/// The service of type `kind` when it is one of `kinds`.
fn known(kinds: &[&'static str], kind: &str, control_url: String) -> Option<Service> {
    let kind = kinds.iter().copied().find(|known| *known == kind)?;
    Some(Service { kind, control_url })
}

/// The type and control URL of each service in the `description`.
fn listed(description: &str, location: &str) -> Vec<(String, String)> {
    let base = element(description, "URLBase").and_then(|base| http_url(&base));
    let base = base.as_deref().unwrap_or(location);

    let mut found: Vec<(String, String)> = Vec::new();
    let (mut kind, mut control) = (String::new(), String::new());
    let mut inside = "";
    for token in Tokens(description) {
        match token {
            Token::Start(name) => {
                if name == "service" {
                    kind.clear();
                    control.clear();
                }
                inside = name;
            }
            Token::Text(text) if inside == "serviceType" => kind.push_str(&text),
            Token::Text(text) if inside == "controlURL" => control.push_str(&text),
            Token::Text(_) => {}
            Token::End(name) => {
                if name == "service"
                    && let Some(url) = resolve(base, control.trim())
                {
                    found.push((kind.trim().to_owned(), url));
                }
                inside = "";
            }
        }
    }

    found
}

/// `url` when it is plain HTTP with a host and nothing that could break a request line.
fn http_url(url: &str) -> Option<String> {
    let scheme = url.get(..7)?;
    let host = url[7..].split(['/', '?', '#']).next()?;
    let clean = url.bytes().all(|b| b.is_ascii_graphic());
    (scheme.eq_ignore_ascii_case("http://") && !host.is_empty() && clean).then(|| url.to_owned())
}

/// `url` as seen from the document at `base` (a URL that passed [`http_url`]).
fn resolve(base: &str, url: &str) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    if url.contains("://") {
        return http_url(url);
    }
    if url.starts_with("//") {
        return http_url(&format!("http:{url}"));
    }
    let base = base.split(['?', '#']).next()?;
    let path = base.get(7..)?.find('/').map_or(base.len(), |at| at + 7);
    let (origin, path) = base.split_at(path);
    if url.starts_with('/') {
        return http_url(&format!("{origin}{url}"));
    }
    let folder = path.rfind('/').map_or("", |at| &path[..at]);
    http_url(&format!("{origin}{folder}/{url}"))
}

/// A SOAP request to the router. Mappings are TCP, from the port to the same port of the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    GetExternalIpAddress,
    GetStatusInfo,
    GetFirewallStatus,
    GetSpecificPortMappingEntry {
        port: u16,
    },
    AddPortMapping {
        port: u16,
        client: Ipv4Addr,
        lease: u32,
    },
    DeletePortMapping {
        port: u16,
    },
    /// Lets any remote host reach `port` of `client` over TCP.
    AddPinhole {
        client: Ipv6Addr,
        port: u16,
        lease: u32,
    },
    UpdatePinhole {
        id: u16,
        lease: u32,
    },
    DeletePinhole {
        id: u16,
    },
}

impl Action {
    pub fn name(&self) -> &'static str {
        match self {
            Self::GetExternalIpAddress => "GetExternalIPAddress",
            Self::GetStatusInfo => "GetStatusInfo",
            Self::GetFirewallStatus => "GetFirewallStatus",
            Self::GetSpecificPortMappingEntry { .. } => "GetSpecificPortMappingEntry",
            Self::AddPortMapping { .. } => "AddPortMapping",
            Self::DeletePortMapping { .. } => "DeletePortMapping",
            Self::AddPinhole { .. } => "AddPinhole",
            Self::UpdatePinhole { .. } => "UpdatePinhole",
            Self::DeletePinhole { .. } => "DeletePinhole",
        }
    }

    /// The `SOAPAction` header's value, quotes included, for a [`Service::kind`].
    pub fn header(&self, kind: &str) -> String {
        format!("\"{kind}#{}\"", self.name())
    }

    /// The request's body for a [`Service::kind`].
    pub fn body(&self, kind: &str) -> String {
        let name = self.name();
        let arguments: String = self
            .arguments()
            .iter()
            .map(|(name, value)| format!("<{name}>{value}</{name}>"))
            .collect();
        format!(
            "<?xml version=\"1.0\"?>\r\n\
             <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
             <s:Body><u:{name} xmlns:u=\"{kind}\">{arguments}</u:{name}></s:Body></s:Envelope>\r\n"
        )
    }

    /// In the standard's order, which some routers require. No value needs escaping.
    fn arguments(&self) -> Vec<(&'static str, String)> {
        let entry = |port: u16| {
            vec![
                ("NewRemoteHost", String::new()),
                ("NewExternalPort", port.to_string()),
                ("NewProtocol", "TCP".to_owned()),
            ]
        };
        match *self {
            Self::GetExternalIpAddress | Self::GetStatusInfo | Self::GetFirewallStatus => Vec::new(),
            Self::GetSpecificPortMappingEntry { port } | Self::DeletePortMapping { port } => entry(port),
            Self::AddPortMapping { port, client, lease } => {
                let mut arguments = entry(port);
                arguments.extend([
                    ("NewInternalPort", port.to_string()),
                    ("NewInternalClient", client.to_string()),
                    ("NewEnabled", "1".to_owned()),
                    ("NewPortMappingDescription", "CapturaX".to_owned()),
                    ("NewLeaseDuration", lease.to_string()),
                ]);
                arguments
            }
            // An empty host and port 0 are any remote; protocol 6 is TCP.
            Self::AddPinhole { client, port, lease } => vec![
                ("RemoteHost", String::new()),
                ("RemotePort", "0".to_owned()),
                ("InternalClient", client.to_string()),
                ("InternalPort", port.to_string()),
                ("Protocol", "6".to_owned()),
                ("LeaseTime", lease.to_string()),
            ],
            Self::UpdatePinhole { id, lease } => {
                vec![("UniqueID", id.to_string()), ("NewLeaseTime", lease.to_string())]
            }
            Self::DeletePinhole { id } => vec![("UniqueID", id.to_string())],
        }
    }
}

/// Whether the router did what was asked, from its answer's HTTP status and body. A success's body
/// is not checked: some routers send a broken one.
pub fn accepted(status: u16, body: &str) -> Result<(), UpnpError> {
    if let Some(code) = fault(body) {
        return Err(UpnpError::from_code(code));
    }
    match status {
        200..=299 => Ok(()),
        _ => Err(UpnpError::Network(format!("HTTP {status}"))),
    }
}

/// The UPnP error code of a SOAP fault.
pub fn fault(body: &str) -> Option<u16> {
    element(body, "errorCode")?.parse().ok()
}

/// `GetExternalIPAddress`'s answer. `0.0.0.0` while the router's internet side is down.
pub fn external_address(body: &str) -> Option<Ipv4Addr> {
    element(body, "NewExternalIPAddress")?.parse().ok()
}

/// `GetStatusInfo`'s answer. `Up` is the word of another action, which some routers give here.
pub fn is_connected(body: &str) -> Option<bool> {
    let status = element(body, "NewConnectionStatus")?;
    Some(status == "Connected" || status == "Up")
}

/// Whether the IPv6 firewall is on, in `GetFirewallStatus`'s answer.
pub fn firewall_state(body: &str) -> Option<bool> {
    // The standard's three ways to write a boolean.
    match element(body, "FirewallEnabled")?.as_str() {
        "1" | "true" | "yes" => Some(true),
        "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// The PC and its port that a port is mapped to, in `GetSpecificPortMappingEntry`'s answer.
pub fn mapped_client(body: &str) -> Option<SocketAddrV4> {
    let client = element(body, "NewInternalClient")?.parse().ok()?;
    let port = element(body, "NewInternalPort")?.parse().ok()?;
    Some(SocketAddrV4::new(client, port))
}

/// The new pinhole's id, in `AddPinhole`'s answer.
pub fn pinhole_id(body: &str) -> Option<u16> {
    element(body, "UniqueID")?.parse().ok()
}

/// The trimmed text of the first `name` element, whatever its namespace prefix.
fn element(xml: &str, name: &str) -> Option<String> {
    let mut tokens = Tokens(xml);
    tokens.find(|token| matches!(token, Token::Start(start) if *start == name))?;
    let mut text = String::new();
    for token in tokens {
        match token {
            Token::Text(part) => text.push_str(&part),
            Token::Start(_) | Token::End(_) => break,
        }
    }
    Some(text.trim().to_owned())
}

#[derive(Debug, PartialEq, Eq)]
enum Token<'a> {
    /// A tag's name without its namespace prefix. `<a/>` gives a start and no end, which is enough
    /// here: an empty element has nothing to read.
    Start(&'a str),
    End(&'a str),
    Text(String),
}

/// The tags and texts of an XML document, in order; comments, declarations and attributes are
/// skipped. It checks nothing: routers send broken XML, and only a few elements are read. A tag
/// that is cut ends the document.
struct Tokens<'a>(&'a str);

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let xml = self.0;
            if xml.is_empty() {
                return None;
            }
            if !xml.starts_with('<') {
                let end = xml.find('<').unwrap_or(xml.len());
                self.0 = &xml[end..];
                return Some(Token::Text(unescape(&xml[..end])));
            }
            if let Some(comment) = xml.strip_prefix("<!--") {
                self.0 = after(comment, "-->");
                continue;
            }
            if let Some(data) = xml.strip_prefix("<![CDATA[") {
                let end = data.find("]]>").unwrap_or(data.len());
                self.0 = after(data, "]]>");
                return Some(Token::Text(data[..end].to_owned()));
            }
            let Some(end) = tag_end(xml) else {
                self.0 = "";
                return None;
            };
            self.0 = &xml[end + 1..];
            let tag = &xml[1..end];
            if tag.starts_with(['?', '!']) {
                continue;
            }
            let (closing, tag) = tag.strip_prefix('/').map_or((false, tag), |tag| (true, tag));
            let name = tag.split(|c: char| c.is_whitespace() || c == '/').next()?;
            let name = name.rsplit(':').next()?;
            return Some(if closing { Token::End(name) } else { Token::Start(name) });
        }
    }
}

/// What follows `mark` in `text`; nothing when it is missing.
fn after<'a>(text: &'a str, mark: &str) -> &'a str {
    text.split_once(mark).map_or("", |(_, rest)| rest)
}

/// Where the tag at the start of `xml` closes; a `>` inside a quoted attribute does not count.
fn tag_end(xml: &str) -> Option<usize> {
    let mut quote = None;
    xml.bytes().position(|byte| {
        match (quote, byte) {
            (None, b'>') => return true,
            (None, b'"' | b'\'') => quote = Some(byte),
            (Some(open), byte) if open == byte => quote = None,
            _ => {}
        }
        false
    })
}

/// The five named entities. `&amp;` last, so that an escaped entity stays text.
fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved description or answer (tests/data/upnp/README.md gives each one's source).
    macro_rules! data {
        ($name:literal) => {
            include_str!(concat!("../tests/data/upnp/", $name))
        };
    }

    const IP1: &str = "urn:schemas-upnp-org:service:WANIPConnection:1";
    const IP2: &str = "urn:schemas-upnp-org:service:WANIPConnection:2";
    const PPP1: &str = "urn:schemas-upnp-org:service:WANPPPConnection:1";
    const PPP2: &str = "urn:schemas-upnp-org:service:WANPPPConnection:2";
    const FIREWALL: &str = "urn:schemas-upnp-org:service:WANIPv6FirewallControl:1";

    #[test]
    fn requests_go_only_to_the_local_network() {
        for (url, expected) in [
            (
                "http://192.168.1.1:5000/ctl?a=1#b",
                Some(("192.168.1.1:5000", "/ctl?a=1")),
            ),
            ("http://10.0.0.1", Some(("10.0.0.1:80", "/"))),
            ("http://127.0.0.1?a", Some(("127.0.0.1:80", "/?a"))),
            ("http://203.0.113.7/ctl", None),
            ("http://router.lan/ctl", None),
            ("http://user@192.168.1.1/ctl", None),
            ("http://192.168.1.1:99999/ctl", None),
            ("http://[fe80::1]:5000/ctl", None),
        ] {
            let found = target(url).map(|(address, _, path)| (address.to_string(), path));
            let expected = expected.map(|(address, path)| (address.to_owned(), path.to_owned()));
            assert_eq!(found, expected, "{url}");
        }
    }

    #[test]
    fn an_answer_is_read_as_soon_as_it_is_whole() {
        let body = |text: &str| Ok(Some((200, text.to_owned())));
        let sized = b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabcd";
        assert_eq!(read_answer(sized, false), body("abcd"));
        assert_eq!(read_answer(&sized[..sized.len() - 1], false), Ok(None));
        assert_eq!(read_answer(&sized[..sized.len() - 1], true), body("abc"));
        assert_eq!(read_answer(&sized[..20], false), Ok(None));
        assert!(read_answer(&sized[..20], true).is_err());
        assert!(read_answer(b"SSH-2.0-dropbear\r\n", false).is_err());
        assert!(read_answer(b"", true).is_err());

        let without_length = b"HTTP/1.0 200 OK\r\n\r\nabcd";
        assert_eq!(read_answer(without_length, false), Ok(None));
        assert_eq!(read_answer(without_length, true), body("abcd"));

        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n1;x\r\nd\r\n0\r\n\r\n";
        assert_eq!(read_answer(chunked, false), body("abcd"));
        for end in 0..chunked.len() - 4 {
            assert_eq!(read_answer(&chunked[..end], false), Ok(None), "{end}");
        }
        let huge = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nabc";
        assert_eq!(read_answer(huge, false), Ok(None));
    }

    #[test]
    fn a_saved_opening_gives_its_router_back() {
        let url = "http://192.168.1.1:5000/ctl";
        let port = Opening::Port {
            port: 8787,
            client: Ipv4Addr::new(192, 168, 1, 10),
        };
        let pinhole = Opening::Pinhole {
            id: 7,
            client: "2001:db8::10".parse().unwrap(),
        };
        for (kind, opening, other) in [(IP1, port, pinhole), (PPP2, port, pinhole), (FIREWALL, pinhole, port)] {
            let router = router_at(kind, url).unwrap();
            let service = router.service(&opening).unwrap();
            assert_eq!((service.kind, service.control_url.as_str()), (kind, url));
            assert_eq!(router.service(&other), None);
        }
        assert_eq!(router_at("urn:schemas-upnp-org:service:Layer3Forwarding:1", url), None);
        assert_eq!(router_at(IP1, "ftp://192.168.1.1/ctl"), None);
    }

    #[test]
    fn the_search_names_the_gateway() {
        assert_eq!(
            search(GATEWAYS[1]),
            "M-SEARCH * HTTP/1.1\r\n\
             HOST: 239.255.255.250:1900\r\n\
             MAN: \"ssdp:discover\"\r\n\
             MX: 1\r\n\
             ST: urn:schemas-upnp-org:device:InternetGatewayDevice:2\r\n\r\n"
        );
    }

    #[test]
    fn the_location_is_read_from_a_gateways_answer() {
        let answer = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=120\r\n\
                      ST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\nEXT:\r\n\
                      Location:http://192.168.1.1:5000/rootDesc.xml \r\n\r\n";
        let url = Some("http://192.168.1.1:5000/rootDesc.xml".to_owned());
        assert_eq!(location(answer.as_bytes()), url);
        // Without the empty line at the end.
        assert_eq!(location(answer.trim_end().as_bytes()), url);
        assert_eq!(location(answer.replace("\r\n", "\n").as_bytes()), url);
    }

    #[test]
    fn other_answers_give_no_location() {
        let answer = |first: &str, st: &str, location: &str| {
            format!("{first}\r\nST: {st}\r\nLOCATION: {location}\r\n\r\n").into_bytes()
        };
        let (ok, url) = ("HTTP/1.1 200 OK", "http://192.168.1.1/d.xml");
        assert!(location(&answer(ok, GATEWAYS[0], url)).is_some());
        for other in [
            answer("NOTIFY * HTTP/1.1", GATEWAYS[0], url),
            answer("HTTP/1.1 404 Not Found", GATEWAYS[0], url),
            answer(ok, "urn:schemas-upnp-org:device:MediaServer:1", url),
            answer(ok, GATEWAYS[0], "https://192.168.1.1/d.xml"),
            answer(ok, GATEWAYS[0], "http:///d.xml"),
            answer(ok, GATEWAYS[0], "http://192.168.1.1/d x.xml"),
            answer(ok, GATEWAYS[0], ""),
            b"HTTP/1.1 200 OK\r\n\r\n".to_vec(),
            vec![0xff; 40],
            Vec::new(),
        ] {
            assert_eq!(location(&other), None, "{}", String::from_utf8_lossy(&other));
        }
    }

    #[test]
    fn the_saved_descriptions_give_their_services() {
        let at = "http://192.168.1.1:5000/desc.xml";
        // (description, connection, its path, the firewall's path); the base is `at`'s, or URLBase.
        let routers = [
            (data!("desc-miniupnpd.xml"), IP2, "/ctl/IPConn", Some("/ctl/IP6FCtl")),
            (data!("desc-miniupnpd-asus-rtac87u.xml"), IP1, "/ctl/IPConn", None),
            (
                data!("desc-fritzbox.xml"),
                IP1,
                "/igdupnp/control/WANIPConn1",
                Some("/igd2upnp/control/WANIPv6Firewall1"),
            ),
            (
                data!("desc-fritzbox-igd2.xml"),
                IP2,
                "/igd2upnp/control/WANIPConn2",
                Some("/igd2upnp/control/WANIPv6Firewall1"),
            ),
            (
                data!("desc-fritzbox-7590-fritzconnection.xml"),
                IP1,
                "/igdupnp/control/WANIPConn1",
                Some("/igd2upnp/control/WANIPv6Firewall1"),
            ),
            (data!("desc-tplink.xml"), IP1, "/ipc1677027382214178", None),
            (data!("desc-tplink-wr1043nd.xml"), IP1, "/ipc", None),
            (
                data!("desc-tplink-wr841n-firmware.xml"),
                IP1,
                "/upnp/control/WANIPConn1",
                None,
            ),
            (
                data!("desc-livebox.xml"),
                PPP2,
                "/87895a19/upnp/control/WANIPConn1",
                Some("/87895a19/upnp/control/WANIPv6FwCtrl1"),
            ),
        ];
        for (description, kind, path, firewall) in routers {
            let service = |kind, path: &str| Service {
                kind,
                control_url: format!("http://192.168.1.1:5000{path}"),
            };
            let expected = Services {
                connection: Some(service(kind, path)),
                firewall: firewall.map(|path| service(FIREWALL, path)),
            };
            assert_eq!(services(description, at), expected);
        }
    }

    #[test]
    fn the_url_base_wins_over_the_location() {
        let at = "http://10.0.0.1:80/desc.xml";
        let linksys = services(data!("desc-linksys-wag200g.xml"), at).connection.unwrap();
        assert_eq!(linksys.kind, PPP1);
        assert_eq!(linksys.control_url, "http://192.168.1.1:49152/upnp/control/WANPPPConn1");
        // It has both: WANIPConnection wins.
        let arris = services(data!("desc-arris-nvg578lx.xml"), at).connection.unwrap();
        assert_eq!(arris.kind, IP1);
        assert_eq!(arris.control_url, "http://192.168.1.254:5000/wipc_cont");
    }

    #[test]
    fn wanipconnection_wins_even_when_it_comes_last() {
        let service = |kind: &str, url: &str| {
            format!("<service><serviceType>{kind}</serviceType><controlURL>{url}</controlURL></service>")
        };
        let description = format!("<root>{}{}</root>", service(PPP1, "/ppp"), service(IP2, "/ip"));
        let found = services(&description, "http://r/d.xml").connection.unwrap();
        assert_eq!((found.kind, found.control_url.as_str()), (IP2, "http://r/ip"));
        // Without a usable URL it does not count.
        let description = format!("<root>{}{}</root>", service(PPP1, "/ppp"), service(IP2, ""));
        assert_eq!(services(&description, "http://r/d.xml").connection.unwrap().kind, PPP1);
    }

    #[test]
    fn a_page_that_is_not_a_description_gives_no_services() {
        for text in [
            "",
            "<html><body>404</body></html>",
            "<root><service><serviceType>",
            "<",
            "a > b",
        ] {
            assert_eq!(services(text, "http://r/d.xml"), Services::default(), "{text}");
        }
    }

    #[test]
    fn control_urls_are_resolved() {
        let base = "http://192.168.1.1:5000/igd/desc.xml?x=/1";
        for (url, expected) in [
            ("/ctl", Some("http://192.168.1.1:5000/ctl")),
            ("ctl", Some("http://192.168.1.1:5000/igd/ctl")),
            ("http://192.168.1.1:80/ctl", Some("http://192.168.1.1:80/ctl")),
            ("//192.168.1.1:81/ctl", Some("http://192.168.1.1:81/ctl")),
            ("https://192.168.1.1/ctl", None),
            ("/ctl HTTP/1.1\r\nX: y", None),
            ("", None),
        ] {
            assert_eq!(resolve(base, url).as_deref(), expected, "{url}");
        }
        // A base without a path, as URLBase often is.
        for url in ["/ctl", "ctl"] {
            assert_eq!(
                resolve("http://192.168.1.1:5000", url).as_deref(),
                Some("http://192.168.1.1:5000/ctl")
            );
        }
    }

    #[test]
    fn the_scanner_skips_what_is_not_content() {
        let xml =
            "<?xml version=\"1.0\"?><!DOCTYPE x><!-- <a>no</a> --><p:a t='>' >1 &amp;lt;<![CDATA[<2>]]></p:a ><b/>";
        assert_eq!(
            Tokens(xml).collect::<Vec<_>>(),
            [
                Token::Start("a"),
                Token::Text("1 &lt;".to_owned()),
                Token::Text("<2>".to_owned()),
                Token::End("a"),
                Token::Start("b"),
            ]
        );
        assert_eq!(element(xml, "a").as_deref(), Some("1 &lt;<2>"));
        assert_eq!(element(xml, "b").as_deref(), Some(""));
        assert_eq!(element(xml, "c"), None);
    }

    #[test]
    fn a_request_is_a_soap_envelope() {
        let action = Action::AddPortMapping {
            port: 8787,
            client: Ipv4Addr::new(192, 168, 1, 10),
            lease: LEASE,
        };
        assert_eq!(action.header(IP1), format!("\"{IP1}#AddPortMapping\""));
        assert_eq!(
            action.body(IP1),
            "<?xml version=\"1.0\"?>\r\n\
             <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
             <u:AddPortMapping xmlns:u=\"urn:schemas-upnp-org:service:WANIPConnection:1\">\
             <NewRemoteHost></NewRemoteHost><NewExternalPort>8787</NewExternalPort>\
             <NewProtocol>TCP</NewProtocol><NewInternalPort>8787</NewInternalPort>\
             <NewInternalClient>192.168.1.10</NewInternalClient><NewEnabled>1</NewEnabled>\
             <NewPortMappingDescription>CapturaX</NewPortMappingDescription>\
             <NewLeaseDuration>3600</NewLeaseDuration>\
             </u:AddPortMapping></s:Body></s:Envelope>\r\n"
        );
    }

    #[test]
    fn each_action_has_its_arguments_in_order() {
        let client = "2001:db8::10".parse().unwrap();
        let entry = "<NewRemoteHost></NewRemoteHost><NewExternalPort>8787</NewExternalPort>\
                     <NewProtocol>TCP</NewProtocol>";
        for (action, name, arguments) in [
            (Action::GetExternalIpAddress, "GetExternalIPAddress", ""),
            (Action::GetStatusInfo, "GetStatusInfo", ""),
            (Action::GetFirewallStatus, "GetFirewallStatus", ""),
            (
                Action::GetSpecificPortMappingEntry { port: 8787 },
                "GetSpecificPortMappingEntry",
                entry,
            ),
            (Action::DeletePortMapping { port: 8787 }, "DeletePortMapping", entry),
            (
                Action::AddPinhole {
                    client,
                    port: 8787,
                    lease: LEASE,
                },
                "AddPinhole",
                "<RemoteHost></RemoteHost><RemotePort>0</RemotePort>\
                 <InternalClient>2001:db8::10</InternalClient><InternalPort>8787</InternalPort>\
                 <Protocol>6</Protocol><LeaseTime>3600</LeaseTime>",
            ),
            (
                Action::UpdatePinhole { id: 7, lease: LEASE },
                "UpdatePinhole",
                "<UniqueID>7</UniqueID><NewLeaseTime>3600</NewLeaseTime>",
            ),
            (
                Action::DeletePinhole { id: 7 },
                "DeletePinhole",
                "<UniqueID>7</UniqueID>",
            ),
        ] {
            let call = format!("<u:{name} xmlns:u=\"{FIREWALL}\">{arguments}</u:{name}>");
            assert!(action.body(FIREWALL).contains(&call), "{name}");
        }
    }

    #[test]
    fn the_external_address_is_read_from_every_router() {
        for (body, address) in [
            (data!("soap-GetExternalIPAddress.xml"), "1.2.3.4"),
            (data!("soap-GetExternalIPAddress-miniupnpd-src.xml"), "203.0.113.7"),
            (data!("soap-GetExternalIPAddress-libupnp-wanppp.xml"), "203.0.113.10"),
            (data!("soap-GetExternalIPAddress-arris.xml"), "203.0.113.88"),
            (data!("soap-GetExternalIPAddress-tplink-er605.xml"), "203.0.113.99"),
        ] {
            assert_eq!(accepted(200, body), Ok(()));
            assert_eq!(external_address(body), Some(address.parse().unwrap()));
        }
        assert_eq!(external_address("<NewExternalIPAddress></NewExternalIPAddress>"), None);
        assert_eq!(external_address(data!("fault-501.xml")), None);
    }

    #[test]
    fn the_mapped_client_and_the_pinhole_id_are_read() {
        let mapped = mapped_client(data!("soap-GetSpecificPortMappingEntry.xml"));
        assert_eq!(mapped, Some("192.168.10.110:12345".parse().unwrap()));
        let mapped = mapped_client(data!("soap-GetSpecificPortMappingEntry-miniupnpd-src.xml"));
        assert_eq!(mapped, Some("192.168.1.10:40000".parse().unwrap()));
        assert_eq!(
            mapped_client("<NewInternalClient>192.168.1.10</NewInternalClient>"),
            None
        );
        assert_eq!(pinhole_id(data!("soap-AddPinhole.xml")), Some(1));
        assert_eq!(pinhole_id(data!("soap-AddPinhole-miniupnpd-src.xml")), Some(7));
        assert_eq!(pinhole_id(data!("soap-DeletePinhole.xml")), None);
    }

    #[test]
    fn the_connection_and_the_firewall_states_are_read() {
        assert_eq!(is_connected(data!("soap-GetStatusInfo-miniupnpd-src.xml")), Some(true));
        let status = |text: &str| is_connected(&format!("<NewConnectionStatus>{text}</NewConnectionStatus>"));
        assert_eq!(status("Up"), Some(true));
        for other in ["Disconnected", "Connecting", "Unconfigured", ""] {
            assert_eq!(status(other), Some(false), "{other}");
        }
        assert_eq!(is_connected(data!("fault-501.xml")), None);

        assert_eq!(
            firewall_state(data!("soap-GetFirewallStatus-miniupnpd-src.xml")),
            Some(false)
        );
        let firewall = |text: &str| firewall_state(&format!("<FirewallEnabled>{text}</FirewallEnabled>"));
        for (text, state) in [
            ("1", Some(true)),
            ("true", Some(true)),
            ("false", Some(false)),
            ("", None),
        ] {
            assert_eq!(firewall(text), state, "{text}");
        }
        assert_eq!(firewall_state(data!("fault-501.xml")), None);
    }

    #[test]
    fn answers_without_values_are_accepted_even_when_broken() {
        for body in [
            data!("soap-AddPortMapping.xml"),
            data!("soap-AddPortMapping-mikrotik.xml"),
            data!("soap-AddPortMapping-miniupnpd-src.xml"),
            data!("soap-AddPortMapping-tplink-er605.xml"),
            data!("soap-DeletePortMapping.xml"),
            data!("soap-DeletePortMapping-miniupnpd-src.xml"),
            data!("soap-DeletePortMapping-broken-namespace.xml"),
            data!("soap-DeletePortMapping-broken-unbound-prefix.xml"),
            data!("soap-UpdatePinhole.xml"),
            data!("soap-DeletePinhole.xml"),
            "",
        ] {
            assert_eq!(accepted(200, body), Ok(()), "{body}");
        }
    }

    #[test]
    fn faults_give_their_error() {
        for (body, error) in [
            (data!("fault-718.xml"), UpnpError::Conflict),
            (data!("fault-725.xml"), UpnpError::Refused(ONLY_PERMANENT_LEASES)),
            (
                data!("fault-725-mikrotik-tcpdump.http"),
                UpnpError::Refused(ONLY_PERMANENT_LEASES),
            ),
            (data!("fault-606.xml"), UpnpError::Refused(606)),
            (data!("fault-606-fritzbox.xml"), UpnpError::Refused(606)),
            (data!("fault-501.xml"), UpnpError::Refused(501)),
            (data!("fault-402-arris.xml"), UpnpError::Refused(402)),
            (data!("fault-402-tplink-er605.xml"), UpnpError::Refused(402)),
        ] {
            assert_eq!(accepted(500, body), Err(error.clone()));
            // A fault counts whatever the status says.
            assert_eq!(accepted(200, body), Err(error));
        }
        let error = UpnpError::Network("HTTP 404".to_owned());
        assert_eq!(accepted(404, "<html>Not Found</html>"), Err(error));
    }
}
