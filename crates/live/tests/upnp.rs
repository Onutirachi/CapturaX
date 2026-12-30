//! The UPnP client against a fake router on 127.0.0.1 (research R14, quickstart §5): SSDP on a test
//! port, the description and the SOAP answers of real routers (data/upnp/README.md).

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use capturax_live::upnp::{self, Opening, Router, UpnpError};

macro_rules! data {
    ($name:literal) => {
        include_str!(concat!("data/upnp/", $name))
    };
}

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const WAIT: Duration = Duration::from_secs(2);
const PORT: u16 = 8787;
const PC: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 10);
const PC6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0x10);
const MAPPED: Opening = Opening::Port { port: PORT, client: PC };
const PINHOLE: Opening = Opening::Pinhole { id: 7, client: PC6 };

const IP1: &str = "urn:schemas-upnp-org:service:WANIPConnection:1";
const IP2: &str = "urn:schemas-upnp-org:service:WANIPConnection:2";
const FIREWALL: &str = "urn:schemas-upnp-org:service:WANIPv6FirewallControl:1";

/// `WANIPConnection:1` alone.
const IGD1: &str = data!("desc-miniupnpd-asus-rtac87u.xml");
/// `WANIPConnection:2` and the IPv6 firewall.
const IGD2: &str = data!("desc-miniupnpd.xml");

/// An answer of the fake router: the action it is for, the HTTP status, the body.
type Reply = (&'static str, u16, &'static str);

/// A request as the fake router got it.
#[derive(Debug, Clone)]
struct Request {
    path: String,
    /// The `SOAPAction`, without its quotes.
    action: String,
    body: String,
}

/// A router that gives its replies in order, each to its own action only.
struct FakeRouter {
    ssdp: SocketAddrV4,
    http: SocketAddr,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl FakeRouter {
    fn new(description: &'static str, replies: &[Reply]) -> Self {
        Self::at(LOCAL, description, replies)
    }

    /// At another loopback address: a second router.
    fn at(ip: Ipv4Addr, description: &'static str, replies: &[Reply]) -> Self {
        let listener = TcpListener::bind((ip, 0)).unwrap();
        let http = listener.local_addr().unwrap();
        let ssdp = answer_searches(&[&description_at(http)]);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (log, mut replies) = (requests.clone(), replies.to_vec());
        // The thread ends with the tests' process.
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let request = read_request(&mut stream);
                let answer = if request.action.is_empty() {
                    assert_eq!(request.path, "/rootDesc.xml");
                    chunked(description)
                } else {
                    let asked = request.action.clone();
                    let name = asked.split_once('#').unwrap().1;
                    log.lock().unwrap().push(request);
                    // In order; one that names its service (`service#action`) waits for that one, since
                    // services are asked side by side.
                    let (_, status, body) = replies
                        .iter()
                        .position(|(action, ..)| !action.contains('#') || asked.ends_with(action))
                        .map(|at| replies.remove(at))
                        .filter(|(action, ..)| action.contains('#') || *action == name)
                        .unwrap_or_else(|| panic!("{asked} was not expected"));
                    sized(status, body)
                };
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        Self { ssdp, http, requests }
    }

    fn discover(&self) -> Router {
        // As the default gateway: found at once.
        upnp::discover_at(self.ssdp, LOCAL, Some(LOCAL), WAIT).unwrap()
    }

    /// The actions asked so far, as `service#action`.
    fn actions(&self) -> Vec<String> {
        self.requests.lock().unwrap().iter().map(|r| r.action.clone()).collect()
    }

    fn request(&self, index: usize) -> Request {
        self.requests.lock().unwrap()[index].clone()
    }
}

fn description_at(http: SocketAddr) -> String {
    format!("http://{http}/rootDesc.xml")
}

/// An HTTP answer in two chunks, as some routers send their description.
fn chunked(body: &str) -> String {
    let (first, rest) = body.split_at(1000);
    format!(
        "HTTP/1.1 200 OK\r\nTRANSFER-ENCODING: chunked\r\n\r\n{:x}\r\n{first}\r\n{:x}\r\n{rest}\r\n0\r\n\r\n",
        first.len(),
        rest.len()
    )
}

/// An HTTP answer with miniupnpd's headers; a `body` captured with its own head goes as it is.
fn sized(status: u16, body: &str) -> String {
    if body.starts_with("HTTP/") {
        return body.to_owned();
    }
    format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: text/xml; charset=\"utf-8\"\r\nConnection: close\r\n\
         Content-Length: {}\r\nServer: OpenBSD/6.0 UPnP/1.1 MiniUPnPd/2.0\r\nExt:\r\n\r\n{body}",
        body.len()
    )
}

/// Answers every SSDP search with one answer for each of `locations`; gives the address to search.
fn answer_searches(locations: &[&str]) -> SocketAddrV4 {
    let (socket, address) = udp();
    answer_searches_on(socket, locations);
    address
}

fn answer_searches_on(socket: UdpSocket, locations: &[&str]) {
    let locations: Vec<String> = locations.iter().map(|l| l.to_string()).collect();
    thread::spawn(move || {
        let mut datagram = [0; 2048];
        // Windows makes an answer to a search that already closed an error of the next read.
        loop {
            let Ok((length, from)) = socket.recv_from(&mut datagram) else {
                continue;
            };
            let search = std::str::from_utf8(&datagram[..length]).unwrap();
            assert!(search.starts_with("M-SEARCH * HTTP/1.1\r\n") && search.ends_with("\r\n\r\n"));
            let target = search.lines().find_map(|l| l.strip_prefix("ST: ")).unwrap();
            for location in &locations {
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=120\r\nST: {target}\r\nEXT:\r\nLOCATION: {location}\r\n\r\n"
                );
                let _ = socket.send_to(answer.as_bytes(), from);
            }
        }
    });
}

fn udp() -> (UdpSocket, SocketAddrV4) {
    let socket = UdpSocket::bind((LOCAL, 0)).unwrap();
    let port = socket.local_addr().unwrap().port();
    (socket, SocketAddrV4::new(LOCAL, port))
}

/// Reads one request and checks what every request must have.
fn read_request(stream: &mut TcpStream) -> Request {
    let mut bytes = Vec::new();
    let mut part = [0; 4096];
    loop {
        let length = stream.read(&mut part).unwrap();
        assert!(length > 0, "the request was cut");
        bytes.extend_from_slice(&part[..length]);
        let text = std::str::from_utf8(&bytes).unwrap();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let header = |name: &str| head.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(": "));
        let length = header("Content-Length").map_or(0, |v| v.parse().unwrap());
        if body.len() < length {
            continue;
        }
        assert_eq!(body.len(), length);
        assert_eq!(header("Connection"), Some("close"));
        assert_eq!(header("Host"), Some(stream.local_addr().unwrap().to_string().as_str()));
        return Request {
            path: head.split(' ').nth(1).unwrap().to_owned(),
            action: header("SOAPAction").unwrap_or_default().trim_matches('"').to_owned(),
            body: body.to_owned(),
        };
    }
}

#[test]
fn the_router_is_found_and_gives_its_address() {
    let fake = FakeRouter::new(
        IGD2,
        &[(
            "GetExternalIPAddress",
            200,
            data!("soap-GetExternalIPAddress-miniupnpd-src.xml"),
        )],
    );
    let address = fake.discover().external_ipv4();
    assert_eq!(address, Ok(Ipv4Addr::new(203, 0, 113, 7)));
    let request = fake.request(0);
    assert_eq!(request.path, "/ctl/IPConn");
    assert_eq!(request.action, format!("{IP2}#GetExternalIPAddress"));
}

#[test]
fn a_mapping_is_made_renewed_and_removed() {
    let fake = FakeRouter::new(
        IGD1,
        &[
            ("AddPortMapping", 200, data!("soap-AddPortMapping-miniupnpd-src.xml")),
            (
                "GetSpecificPortMappingEntry",
                200,
                data!("soap-GetSpecificPortMappingEntry-miniupnpd-src.xml"),
            ),
            ("AddPortMapping", 200, data!("soap-AddPortMapping-mikrotik.xml")),
            (
                "DeletePortMapping",
                200,
                data!("soap-DeletePortMapping-broken-namespace.xml"),
            ),
        ],
    );
    let router = fake.discover();
    assert_eq!(router.add_mapping(PORT, PC), Ok(MAPPED));
    assert_eq!(router.mapping(PORT), Ok(Some(SocketAddrV4::new(PC, 40000))));
    assert_eq!(router.renew(&MAPPED), Ok(()));
    assert_eq!(router.remove(&MAPPED), Ok(()));
    let asked = [
        "AddPortMapping",
        "GetSpecificPortMappingEntry",
        "AddPortMapping",
        "DeletePortMapping",
    ];
    assert_eq!(fake.actions(), asked.map(|name| format!("{IP1}#{name}")));
    for add in [0, 2] {
        let body = fake.request(add).body;
        assert!(
            body.contains("<NewInternalClient>192.168.1.10</NewInternalClient>"),
            "{body}"
        );
        assert!(body.contains("<NewLeaseDuration>3600</NewLeaseDuration>"), "{body}");
    }
}

#[test]
fn a_router_without_leases_maps_until_removed() {
    for refusal in [
        data!("fault-725-mikrotik-tcpdump.http"),
        data!("fault-402-tplink-er605.xml"),
        data!("fault-402-arris.xml"),
    ] {
        let fake = FakeRouter::new(
            IGD1,
            &[
                ("AddPortMapping", 500, refusal),
                ("AddPortMapping", 200, data!("soap-AddPortMapping-mikrotik.xml")),
            ],
        );
        assert_eq!(fake.discover().add_mapping(PORT, PC), Ok(MAPPED), "{refusal}");
        assert_eq!(fake.actions().len(), 2);
        assert!(fake.request(1).body.contains("<NewLeaseDuration>0</NewLeaseDuration>"));
    }
}

#[test]
fn a_mapping_refused_without_a_lease_too_is_asked_twice_only() {
    let refusal = ("AddPortMapping", 500, data!("fault-402-arris.xml"));
    let fake = FakeRouter::new(IGD1, &[refusal, refusal]);
    assert_eq!(fake.discover().add_mapping(PORT, PC), Err(UpnpError::Refused(402)));
    assert_eq!(fake.actions().len(), 2);
}

#[test]
fn refusals_give_their_error() {
    let fake = FakeRouter::new(
        IGD1,
        &[
            ("AddPortMapping", 500, data!("fault-718.xml")),
            ("AddPortMapping", 500, data!("fault-606-fritzbox.xml")),
            ("AddPortMapping", 500, data!("fault-501.xml")),
            ("AddPortMapping", 404, "<html>Not Found</html>"),
            ("GetExternalIPAddress", 200, "<html>Sign in</html>"),
        ],
    );
    let router = fake.discover();
    assert_eq!(router.add_mapping(PORT, PC), Err(UpnpError::Conflict));
    assert_eq!(router.add_mapping(PORT, PC), Err(UpnpError::Refused(606)));
    assert_eq!(router.add_mapping(PORT, PC), Err(UpnpError::Refused(501)));
    assert!(matches!(router.add_mapping(PORT, PC), Err(UpnpError::Network(_))));
    assert!(matches!(router.external_ipv4(), Err(UpnpError::Network(_))));
}

#[test]
fn a_pinhole_the_router_does_not_have_counts_as_removed_and_a_port_is_told() {
    // miniupnpd's codes for a missing mapping and a missing pinhole.
    const NO_MAPPING: &str = "<s:Fault><detail><UPnPError><errorCode>714</errorCode></UPnPError></detail></s:Fault>";
    const NO_PINHOLE: &str = "<s:Fault><detail><UPnPError><errorCode>704</errorCode></UPnPError></detail></s:Fault>";
    let fake = FakeRouter::new(
        IGD2,
        &[
            ("GetSpecificPortMappingEntry", 500, NO_MAPPING),
            ("DeletePortMapping", 500, NO_MAPPING),
            ("DeletePinhole", 500, NO_PINHOLE),
            ("UpdatePinhole", 500, NO_PINHOLE),
        ],
    );
    let router = fake.discover();
    assert_eq!(router.mapping(PORT), Ok(None));
    // miniupnpd in secure mode says so too of a port mapped to another address: the caller judges.
    assert_eq!(router.remove(&MAPPED), Err(UpnpError::Refused(upnp::NO_SUCH_ENTRY)));
    assert_eq!(router.remove(&PINHOLE), Ok(()));
    // A renewal must tell: viewers do not get in any more.
    assert_eq!(router.renew(&PINHOLE), Err(UpnpError::Refused(704)));
}

#[test]
fn a_renewal_the_router_does_not_know_is_no_silence() {
    // Invented: a router without UpdatePinhole whose HTTP server only says 404.
    let fake = FakeRouter::new(IGD2, &[("UpdatePinhole", 404, "")]);
    let answer = fake.discover().renew(&PINHOLE);
    assert_eq!(answer, Err(UpnpError::Network("HTTP 404".into())));
}

#[test]
fn a_pinhole_is_made_renewed_and_removed() {
    let fake = FakeRouter::new(
        IGD2,
        &[
            ("AddPinhole", 200, data!("soap-AddPinhole-miniupnpd-src.xml")),
            ("UpdatePinhole", 200, data!("soap-UpdatePinhole.xml")),
            ("DeletePinhole", 200, data!("soap-DeletePinhole.xml")),
        ],
    );
    let router = fake.discover();
    assert_eq!(router.add_pinhole(PC6, PORT), Ok(PINHOLE));
    assert_eq!(router.renew(&PINHOLE), Ok(()));
    assert_eq!(router.remove(&PINHOLE), Ok(()));
    let asked = ["AddPinhole", "UpdatePinhole", "DeletePinhole"];
    assert_eq!(fake.actions(), asked.map(|name| format!("{FIREWALL}#{name}")));
    assert_eq!(fake.request(0).path, "/ctl/IP6FCtl");
    assert!(
        fake.request(0)
            .body
            .contains("<InternalClient>2001:db8::10</InternalClient>")
    );
    assert!(fake.request(2).body.contains("<UniqueID>7</UniqueID>"));
}

#[test]
fn a_router_without_the_ipv6_firewall_opens_no_pinhole() {
    let fake = FakeRouter::new(IGD1, &[]);
    assert_eq!(fake.discover().add_pinhole(PC6, PORT), Err(UpnpError::Unsupported));
    assert!(fake.actions().is_empty());
}

#[test]
fn an_opening_left_by_an_earlier_run_is_removed() {
    let fake = FakeRouter::new(IGD2, &[("DeletePortMapping", 200, data!("soap-DeletePortMapping.xml"))]);
    let found = fake.discover();
    let service = found.service(&MAPPED).unwrap();
    assert_eq!(service.control_url, format!("http://{}/ctl/IPConn", fake.http));
    let router = upnp::router_at(service.kind, &service.control_url).unwrap();
    assert_eq!(router.remove(&MAPPED), Ok(()));
    assert_eq!(fake.actions(), [format!("{IP2}#DeletePortMapping")]);
}

#[test]
fn no_router_gives_no_answer_in_time() {
    let wait = Duration::from_millis(300);
    let (silent, address) = udp();
    let start = Instant::now();
    assert_eq!(upnp::discover_at(address, LOCAL, None, wait), Err(UpnpError::NoAnswer));
    // No one at the address at all.
    drop(silent);
    assert_eq!(upnp::discover_at(address, LOCAL, None, wait), Err(UpnpError::NoAnswer));
    let took = start.elapsed();
    assert!(took >= wait * 2 && took < Duration::from_secs(2), "{took:?}");
}

#[test]
fn another_device_does_not_hide_the_router() {
    let fake = FakeRouter::new(IGD1, &[]);
    let closed = TcpListener::bind((LOCAL, 0)).unwrap().local_addr().unwrap();
    // An address on the internet, a device that refuses the connection, then the router.
    let ssdp = answer_searches(&[
        "http://203.0.113.1/d.xml",
        &format!("http://{closed}/d.xml"),
        &format!("http://{}/rootDesc.xml", fake.http),
    ]);
    // Windows tries a closed port for about 2 s.
    let start = Instant::now();
    let router = upnp::discover_at(ssdp, LOCAL, Some(LOCAL), Duration::from_secs(6));
    assert_eq!(router, Ok(fake.discover()));
    // The others are not waited for.
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
}

const OTHER: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);
const CONNECTED: Reply = ("GetStatusInfo", 200, data!("soap-GetStatusInfo-miniupnpd-src.xml"));
const DISCONNECTED: Reply = (
    "GetStatusInfo",
    200,
    "<NewConnectionStatus>Disconnected</NewConnectionStatus>",
);
const PUBLIC: Reply = (
    "GetExternalIPAddress",
    200,
    data!("soap-GetExternalIPAddress-miniupnpd-src.xml"),
);
const PRIVATE: Reply = (
    "GetExternalIPAddress",
    200,
    "<NewExternalIPAddress>192.168.0.2</NewExternalIPAddress>",
);

/// The router chosen when `first` and then `second` answer.
fn choose(first: &FakeRouter, second: &FakeRouter, gateway: Option<Ipv4Addr>) -> Router {
    let ssdp = answer_searches(&[&description_at(first.http), &description_at(second.http)]);
    upnp::discover_at(ssdp, LOCAL, gateway, Duration::from_millis(600)).unwrap()
}

fn is_at(router: &Router, fake: &FakeRouter) -> bool {
    let service = router.service(&MAPPED).unwrap();
    service.control_url == format!("http://{}/ctl/IPConn", fake.http)
}

#[test]
fn the_default_gateway_wins_and_nothing_more_is_asked() {
    let wrong = FakeRouter::new(IGD1, &[]);
    let gateway = FakeRouter::at(OTHER, IGD1, &[]);
    let start = Instant::now();
    assert!(is_at(&choose(&wrong, &gateway, Some(OTHER)), &gateway));
    assert!(start.elapsed() < Duration::from_millis(600), "{:?}", start.elapsed());
    assert!(wrong.actions().is_empty() && gateway.actions().is_empty());
}

#[test]
fn without_the_gateway_the_best_connected_router_wins() {
    let cases: [(&[Reply], &[Reply]); 3] = [
        (&[CONNECTED, PRIVATE], &[CONNECTED, PUBLIC]),
        (&[DISCONNECTED], &[CONNECTED, PRIVATE]),
        (&[("GetStatusInfo", 500, data!("fault-501.xml"))], &[CONNECTED, PUBLIC]),
    ];
    for (wrong, right) in cases {
        let (wrong, right) = (FakeRouter::new(IGD1, wrong), FakeRouter::at(OTHER, IGD1, right));
        // The gateway did not answer.
        let silent = Some(Ipv4Addr::new(127, 0, 0, 3));
        assert!(is_at(&choose(&wrong, &right, silent), &right));
    }
}

#[test]
fn a_router_that_is_not_the_gateway_is_used_when_alone() {
    let fake = FakeRouter::new(IGD1, &[]);
    let found = upnp::discover_at(fake.ssdp, LOCAL, Some(OTHER), Duration::from_millis(600)).unwrap();
    assert!(is_at(&found, &fake));
    // Nothing to choose from.
    assert!(fake.actions().is_empty());
}

#[test]
fn a_description_that_comes_after_the_search_s_time_still_counts() {
    // The NETGEAR RS700 answers after more than a second (Tailscale's `getUPnPRootDevice`).
    let listener = TcpListener::bind((LOCAL, 0)).unwrap();
    let ssdp = answer_searches(&[&description_at(listener.local_addr().unwrap())]);
    thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        read_request(&mut stream);
        thread::sleep(Duration::from_millis(1300));
        stream.write_all(chunked(IGD1).as_bytes()).unwrap();
    });
    assert!(upnp::discover_at(ssdp, LOCAL, Some(LOCAL), Duration::from_millis(400)).is_ok());
}

#[test]
fn the_connected_service_of_one_router_is_used() {
    // The ARRIS lists WANIPConnection and WANPPPConnection; its PPP one is the one connected.
    let arris = data!("desc-arris-nvg578lx.xml");
    let relative: &'static str = Box::leak(
        arris
            .replace("<URLBase>", "<X>")
            .replace("</URLBase>", "</X>")
            .into_boxed_str(),
    );
    let replies = [
        ("WANIPConnection:1#GetStatusInfo", 200, DISCONNECTED.2),
        ("WANPPPConnection:1#GetStatusInfo", 200, CONNECTED.2),
        ("WANPPPConnection:1#GetExternalIPAddress", 200, PUBLIC.2),
    ];
    let fake = FakeRouter::new(relative, &replies);
    let router = upnp::discover_at(fake.ssdp, LOCAL, Some(LOCAL), WAIT).unwrap();
    assert!(router.service(&MAPPED).unwrap().kind.contains("WANPPPConnection"));
}

#[test]
fn a_gateway_that_answers_only_when_asked_itself_is_found() {
    let fake = FakeRouter::at(OTHER, IGD1, &[]);
    // The search's own address is silent; the gateway listens on the same port.
    let (silent, ssdp, gateway) = (0..20)
        .find_map(|_| {
            let (silent, ssdp) = udp();
            let gateway = UdpSocket::bind((OTHER, ssdp.port())).ok()?;
            Some((silent, ssdp, gateway))
        })
        .unwrap();
    answer_searches_on(gateway, &[&description_at(fake.http)]);
    let found = upnp::discover_at(ssdp, LOCAL, Some(OTHER), Duration::from_millis(600)).unwrap();
    assert!(is_at(&found, &fake));
    // Asked too.
    silent.set_read_timeout(Some(WAIT)).unwrap();
    assert!(silent.recv_from(&mut [0; 2048]).is_ok());
}

#[test]
fn the_gateway_is_asked_first_and_only_at_a_local_address() {
    let ssdp = SocketAddrV4::new(upnp::SSDP.0, upnp::SSDP.1);
    for gateway in [[192, 168, 0, 1], [10, 0, 0, 1], [172, 16, 0, 1], [169, 254, 0, 1]] {
        let gateway = Ipv4Addr::from(gateway);
        let first = SocketAddrV4::new(gateway, 1900);
        assert_eq!(upnp::asked(ssdp, Some(gateway)), [first, ssdp]);
    }
    // A PC directly on the internet (constitution V).
    assert_eq!(upnp::asked(ssdp, Some(Ipv4Addr::new(203, 0, 113, 1))), [ssdp]);
    assert_eq!(upnp::asked(ssdp, None), [ssdp]);
}

#[test]
fn the_search_goes_out_twice() {
    let (socket, address) = udp();
    let search = thread::spawn(move || upnp::discover_at(address, LOCAL, None, Duration::from_millis(600)));
    let mut datagram = [0; 2048];
    let mut times = Vec::new();
    socket.set_read_timeout(Some(WAIT)).unwrap();
    for _ in 0..4 {
        socket.recv_from(&mut datagram).unwrap();
        times.push(Instant::now());
    }
    let apart = times[2] - times[1];
    assert!(apart >= Duration::from_millis(200), "{apart:?}");
    assert_eq!(search.join().unwrap(), Err(UpnpError::NoAnswer));
    socket.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
    assert!(socket.recv_from(&mut datagram).is_err(), "a third search");
}

#[test]
fn the_firewall_s_state_is_asked() {
    let off = data!("soap-GetFirewallStatus-miniupnpd-src.xml");
    let fake = FakeRouter::new(IGD2, &[("GetFirewallStatus", 200, off)]);
    assert_eq!(fake.discover().firewall_enabled(), Ok(false));
    assert_eq!(fake.actions(), [format!("{FIREWALL}#GetFirewallStatus")]);
    let without = FakeRouter::new(IGD1, &[]);
    assert_eq!(without.discover().firewall_enabled(), Err(UpnpError::Unsupported));
}

#[test]
fn a_router_that_stops_answering_is_given_up_after_three_seconds() {
    // Connections wait in the backlog; no one reads them.
    let listener = TcpListener::bind((LOCAL, 0)).unwrap();
    let url = format!("http://{}/ctl", listener.local_addr().unwrap());
    let start = Instant::now();
    let address = upnp::router_at(IP1, &url).unwrap().external_ipv4();
    assert_eq!(address, Err(UpnpError::NoAnswer));
    let took = start.elapsed();
    assert!(took < Duration::from_secs(4), "{took:?}");
}

#[test]
fn nothing_is_sent_outside_the_local_network() {
    let start = Instant::now();
    let router = upnp::router_at(IP1, "http://203.0.113.1/ctl").unwrap();
    assert!(matches!(router.external_ipv4(), Err(UpnpError::Network(_))));
    let took = start.elapsed();
    assert!(took < Duration::from_millis(500), "{took:?}");
}
