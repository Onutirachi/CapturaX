//! The links shown in the Stream panel's Access category (spec FR-013–FR-015, data-model.md
//! "Link", contracts/live.md "links"): what was found about the PC and the router becomes, for
//! each path, an address, a tag, a card and whether it can be copied. Pure.

use std::net::{Ipv4Addr, Ipv6Addr};

/// What the app found, gathered when Access is shown, at Go live and during a live.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The settings' Public address (FR-030); empty or blank is none.
    pub public_address: Option<String>,
    /// The settings' UPnP switch; off, the router is not asked and `router` is ignored.
    pub upnp_enabled: bool,
    /// The configured port.
    pub port: u16,
    /// Another program holds the port (the idle check or the live's bind failed).
    pub port_held_elsewhere: bool,
    /// The router's answers; None when no router answered.
    pub router: Option<RouterFound>,
    /// The STUN lookup's address, when it was made and answered.
    pub stun: Option<Ipv4Addr>,
    /// The default route interface's IPv4 address (`platform::net::local_ipv4`).
    pub local_ipv4: Option<Ipv4Addr>,
    /// A global IPv6 address of the PC (`platform::net::global_ipv6`).
    pub global_ipv6: Option<Ipv6Addr>,
    /// The PC's address the router let inbound IPv6 to the port in for (during a live). It no
    /// longer counts when `global_ipv6` has changed since.
    pub pinhole: Option<Ipv6Addr>,
    /// During a live: no router confirmed that inbound IPv6 comes in, nor said that its firewall is
    /// off (compatibility FR-022).
    pub ipv6_unconfirmed: bool,
}

/// A router that answered UPnP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouterFound {
    /// Its internet address (`GetExternalIPAddress`); None when it gave none. `0.0.0.0`, which
    /// routers give while their internet side is down, reads as none.
    pub external: Option<Ipv4Addr>,
    pub mapping: Mapping,
}

/// The port's mapping on the router.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapping {
    /// Made by the app (during a live).
    Made,
    /// Free to be made, or already ours (idle).
    Possible,
    /// The router refused it.
    Refused,
    /// Another host of the network holds it.
    Conflict,
}

/// The three paths, in the segmented control's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    Ipv4,
    Ipv6,
    Local,
}

/// The tag beside the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    /// Green: the router opened the port (IPv4) or let inbound IPv6 in.
    Upnp,
    /// Red: the router's internet address is shared or private.
    Cgnat,
    /// Amber: the router's internet address is public but not the one looked up: another NAT stands
    /// before it, or the PC uses a VPN and the link still works (compatibility FR-021).
    MaybeCgnat,
    /// Red: the router refused the port, or another program uses it.
    PortClosed,
    /// No router answered UPnP, or none let inbound IPv6 in: amber when the address is still known,
    /// red when not.
    NoUpnp { known: bool },
}

/// The problem card under the field (shown only when Copy is off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    Cgnat,
    PortClosed,
    NoUpnp,
}

/// A card's one button (FR-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardAction {
    /// **Settings**: Streaming, the Port row lit.
    SettingsPort,
    /// **Settings**: Streaming, the Public address row lit.
    SettingsPublicAddress,
}

impl Card {
    /// `Cgnat` has none: the selector above is its next action.
    pub fn action(self) -> Option<CardAction> {
        match self {
            Card::Cgnat => None,
            Card::PortClosed => Some(CardAction::SettingsPort),
            Card::NoUpnp => Some(CardAction::SettingsPublicAddress),
        }
    }
}

/// One path's link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub path: Path,
    /// None: unknown (the IPv4 field reads "IPv4 unknown").
    pub address: Option<String>,
    pub port: u16,
    pub tag: Option<Tag>,
    pub card: Option<Card>,
    pub copy: bool,
}

impl Link {
    /// `http://<address>:<port>`, an IPv6 address in brackets; None while the address is unknown.
    pub fn url(&self) -> Option<String> {
        let address = self.address.as_deref()?;
        Some(if address.parse::<Ipv6Addr>().is_ok() {
            format!("http://[{address}]:{}", self.port)
        } else {
            format!("http://{address}:{}", self.port)
        })
    }
}

/// The links in [`Path`]'s order: IPv4 and Local always, IPv6 only with a global address.
pub fn links(found: &Found) -> [Option<Link>; 3] {
    let ipv6 = found.global_ipv6.map(|address| Link {
        path: Path::Ipv6,
        address: Some(address.to_string()),
        port: found.port,
        tag: if found.pinhole == Some(address) {
            Some(Tag::Upnp)
        } else {
            (found.upnp_enabled && found.ipv6_unconfirmed).then_some(Tag::NoUpnp { known: true })
        },
        card: None,
        copy: true,
    });
    let local = Link {
        path: Path::Local,
        address: found.local_ipv4.map(|a| a.to_string()),
        port: found.port,
        tag: None,
        card: None,
        copy: found.local_ipv4.is_some(),
    };
    [Some(ipv4(found)), ipv6, Some(local)]
}

/// The IPv4 link: data-model.md's table, row by row, the first match wins.
fn ipv4(found: &Found) -> Link {
    let link = |address: Option<Ipv4Addr>, tag, card, copy| Link {
        path: Path::Ipv4,
        address: address.map(|a| a.to_string()),
        port: found.port,
        tag,
        card,
        copy,
    };
    let public = found.public_address.as_deref().map(str::trim).filter(|a| !a.is_empty());
    if let Some(public) = public {
        return Link {
            address: Some(public.to_owned()),
            ..link(None, None, None, true)
        };
    }
    let router = found.router.filter(|_| found.upnp_enabled);
    let external = router.and_then(|r| r.external).filter(|a| !a.is_unspecified());
    let best_known = external.or(found.stun);
    if found.port_held_elsewhere {
        return link(best_known, Some(Tag::PortClosed), Some(Card::PortClosed), false);
    }
    if let Some(router) = router {
        if let Some(external) = external.filter(|a| !is_public(*a)) {
            return link(Some(external), Some(Tag::Cgnat), Some(Card::Cgnat), false);
        }
        match router.mapping {
            Mapping::Refused | Mapping::Conflict => {
                return link(best_known, Some(Tag::PortClosed), Some(Card::PortClosed), false);
            }
            // The router's address stays in the link: with a VPN, it is the one that works.
            Mapping::Made | Mapping::Possible if differs(external, found.stun) => {
                return link(external, Some(Tag::MaybeCgnat), None, true);
            }
            // A router that opens the port but gives no address and no STUN answer: unknown.
            Mapping::Made | Mapping::Possible if best_known.is_some() => {
                return link(best_known, Some(Tag::Upnp), None, true);
            }
            Mapping::Made | Mapping::Possible => {}
        }
    } else if let Some(stun) = found.stun {
        let tag = found.upnp_enabled.then_some(Tag::NoUpnp { known: true });
        return link(Some(stun), tag, None, true);
    }
    link(None, Some(Tag::NoUpnp { known: false }), Some(Card::NoUpnp), false)
}

/// Both addresses are known, public and not the same.
fn differs(router: Option<Ipv4Addr>, looked_up: Option<Ipv4Addr>) -> bool {
    match (router, looked_up) {
        (Some(router), Some(looked_up)) => router != looked_up && is_public(router) && is_public(looked_up),
        _ => false,
    }
}

/// A shared or private internet address on the router: the private ranges (`10.0.0.0/8`,
/// `172.16.0.0/12`, `192.168.0.0/16`) and the carriers' `100.64.0.0/10`.
pub fn is_cgnat(address: Ipv4Addr) -> bool {
    let [first, second, ..] = address.octets();
    address.is_private() || (first == 100 && second & 0xc0 == 64)
}

/// An address the internet can reach: not shared or private, and not one of a side that is down
/// (`0.0.0.0`) or of the machine or link alone.
pub fn is_public(address: Ipv4Addr) -> bool {
    !RESERVED.iter().any(|(network, bits)| {
        let shift = 32 - bits;
        u32::from(address) >> shift == u32::from(*network) >> shift
    })
}

/// The ranges no router can have as its internet address, with their length in bits: miniupnpc's list
/// (`addr_is_reserved.c`), without the ones kept for documentation and for other services, which no router gets.
const RESERVED: [(Ipv4Addr, u32); 11] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    // DS-Lite: the carrier shares its IPv4 among routers with an address of this one (RFC 6333).
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

/// The settings' Public address (FR-030): an IPv4 address or a host name (labels of letters,
/// digits and inner hyphens, 1–63 characters each, at most 253 in all, the last not all digits).
/// An IPv6 address, a URL or a port is not one; neither is empty text (the field empty means no
/// Public address, which the settings take apart).
pub fn valid_public_address(text: &str) -> bool {
    if text.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    let label = |label: &str| {
        (1..=63).contains(&label.len())
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    text.len() <= 253
        && text.split('.').all(label)
        && !text
            .rsplit('.')
            .next()
            .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORT: u16 = 8787;

    fn v4(text: &str) -> Ipv4Addr {
        text.parse().unwrap()
    }

    /// UPnP on, nothing found yet.
    fn idle() -> Found {
        Found {
            upnp_enabled: true,
            port: PORT,
            local_ipv4: Some(v4("192.168.0.10")),
            ..Found::default()
        }
    }

    fn router(external: &str, mapping: Mapping) -> Option<RouterFound> {
        Some(RouterFound {
            external: Some(v4(external)),
            mapping,
        })
    }

    fn ipv4_of(found: &Found) -> Link {
        let [ipv4, _, _] = links(found);
        ipv4.unwrap()
    }

    /// The IPv4 link's (address, tag, card, copy).
    fn row(found: &Found) -> (Option<String>, Option<Tag>, Option<Card>, bool) {
        let link = ipv4_of(found);
        assert_eq!((link.path, link.port), (Path::Ipv4, PORT));
        (link.address, link.tag, link.card, link.copy)
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    #[test]
    fn a_public_address_wins_over_everything() {
        let found = Found {
            public_address: some(" me.duckdns.org "),
            port_held_elsewhere: true,
            router: router("100.70.1.2", Mapping::Refused),
            stun: Some(v4("203.0.113.9")),
            ..idle()
        };
        assert_eq!(row(&found), (some("me.duckdns.org"), None, None, true));
        // Blank is no address.
        let blank = Found {
            public_address: some("  "),
            stun: Some(v4("203.0.113.9")),
            ..idle()
        };
        assert_eq!(row(&blank).0, some("203.0.113.9"));
    }

    #[test]
    fn a_port_held_elsewhere_is_closed_with_the_best_known_address() {
        let closed = (Some(Tag::PortClosed), Some(Card::PortClosed), false);
        let held = Found {
            port_held_elsewhere: true,
            ..idle()
        };
        let with = |router, stun| Found {
            router,
            stun,
            ..held.clone()
        };
        let stun = Some(v4("203.0.113.9"));
        for (found, address) in [
            (
                with(router("198.51.100.1", Mapping::Possible), stun),
                some("198.51.100.1"),
            ),
            (with(None, stun), some("203.0.113.9")),
            (with(None, None), None),
            // Ahead of CGNAT.
            (with(router("100.64.0.1", Mapping::Possible), None), some("100.64.0.1")),
        ] {
            assert_eq!(row(&found), (address, closed.0, closed.1, closed.2));
        }
    }

    #[test]
    fn a_private_or_shared_router_address_is_cgnat() {
        for external in [
            "10.1.2.3",
            "172.20.0.1",
            "192.168.1.1",
            "100.64.0.1",
            "100.127.255.254",
            "192.0.0.2",
        ] {
            let found = Found {
                router: router(external, Mapping::Made),
                stun: Some(v4("203.0.113.9")),
                ..idle()
            };
            assert_eq!(
                row(&found),
                (some(external), Some(Tag::Cgnat), Some(Card::Cgnat), false),
                "{external}"
            );
        }
    }

    #[test]
    fn a_refused_or_taken_mapping_is_closed() {
        for mapping in [Mapping::Refused, Mapping::Conflict] {
            let found = Found {
                router: router("198.51.100.1", mapping),
                ..idle()
            };
            assert_eq!(
                row(&found),
                (
                    some("198.51.100.1"),
                    Some(Tag::PortClosed),
                    Some(Card::PortClosed),
                    false
                )
            );
        }
    }

    #[test]
    fn a_made_or_possible_mapping_is_upnp() {
        for mapping in [Mapping::Made, Mapping::Possible] {
            // The same address looked up, none, or one that cannot be the internet's.
            for stun in [Some("198.51.100.1"), None, Some("100.64.0.1")] {
                let found = Found {
                    router: router("198.51.100.1", mapping),
                    stun: stun.map(v4),
                    ..idle()
                };
                assert_eq!(row(&found), (some("198.51.100.1"), Some(Tag::Upnp), None, true));
            }
        }
    }

    #[test]
    fn a_router_address_other_than_the_one_looked_up_may_be_cgnat() {
        let differ = |mapping| Found {
            router: router("198.51.100.1", mapping),
            stun: Some(v4("203.0.113.9")),
            ..idle()
        };
        for mapping in [Mapping::Made, Mapping::Possible] {
            assert_eq!(
                row(&differ(mapping)),
                (some("198.51.100.1"), Some(Tag::MaybeCgnat), None, true)
            );
        }
        // After Port closed, and never with UPnP off.
        assert_eq!(row(&differ(Mapping::Refused)).1, Some(Tag::PortClosed));
        let off = Found {
            upnp_enabled: false,
            ..differ(Mapping::Made)
        };
        assert_eq!(row(&off), (some("203.0.113.9"), None, None, true));
    }

    #[test]
    fn a_router_without_an_address_falls_back_to_stun() {
        for external in [None, Some(Ipv4Addr::UNSPECIFIED)] {
            let router = Some(RouterFound {
                external,
                mapping: Mapping::Possible,
            });
            let found = Found {
                router,
                stun: Some(v4("203.0.113.9")),
                ..idle()
            };
            assert_eq!(row(&found), (some("203.0.113.9"), Some(Tag::Upnp), None, true));
            let unknown = Found { stun: None, ..found };
            assert_eq!(
                row(&unknown),
                (None, Some(Tag::NoUpnp { known: false }), Some(Card::NoUpnp), false)
            );
        }
    }

    #[test]
    fn upnp_off_with_stun_has_no_tag() {
        let found = Found {
            upnp_enabled: false,
            // A router found earlier is ignored once UPnP is off.
            router: router("100.64.0.1", Mapping::Refused),
            stun: Some(v4("203.0.113.9")),
            ..idle()
        };
        assert_eq!(row(&found), (some("203.0.113.9"), None, None, true));
    }

    #[test]
    fn no_router_but_stun_is_the_amber_no_upnp() {
        let found = Found {
            stun: Some(v4("203.0.113.9")),
            ..idle()
        };
        assert_eq!(
            row(&found),
            (some("203.0.113.9"), Some(Tag::NoUpnp { known: true }), None, true)
        );
    }

    #[test]
    fn nothing_found_is_ipv4_unknown() {
        let unknown = (None, Some(Tag::NoUpnp { known: false }), Some(Card::NoUpnp), false);
        assert_eq!(row(&idle()), unknown);
        let off = Found {
            upnp_enabled: false,
            ..idle()
        };
        assert_eq!(row(&off), unknown);
        assert_eq!(ipv4_of(&idle()).url(), None);
    }

    #[test]
    fn ipv6_shows_only_with_a_global_address() {
        assert_eq!(links(&idle())[1], None);
        let address: Ipv6Addr = "2a02:8070::5".parse().unwrap();
        let found = Found {
            global_ipv6: Some(address),
            ..idle()
        };
        let ipv6 = links(&found)[1].clone().unwrap();
        assert_eq!(
            ipv6,
            Link {
                path: Path::Ipv6,
                address: some("2a02:8070::5"),
                port: PORT,
                tag: None,
                card: None,
                copy: true,
            }
        );
        assert_eq!(ipv6.url(), some("http://[2a02:8070::5]:8787"));
        let open = Found {
            pinhole: Some(address),
            ..found
        };
        assert_eq!(links(&open)[1].as_ref().unwrap().tag, Some(Tag::Upnp));
        // The PC's address changed during the live: the router lets only the old one in.
        let moved = Found {
            global_ipv6: Some("2a02:8070::6".parse().unwrap()),
            ..open
        };
        assert_eq!(links(&moved)[1].as_ref().unwrap().tag, None);
    }

    #[test]
    fn ipv6_no_router_confirmed_is_the_amber_no_upnp() {
        let address: Ipv6Addr = "2a02:8070::5".parse().unwrap();
        let found = Found {
            global_ipv6: Some(address),
            ipv6_unconfirmed: true,
            ..idle()
        };
        let ipv6 = links(&found)[1].clone().unwrap();
        assert_eq!(
            (ipv6.tag, ipv6.card, ipv6.copy),
            (Some(Tag::NoUpnp { known: true }), None, true)
        );
        let off = Found {
            upnp_enabled: false,
            ..found.clone()
        };
        assert_eq!(links(&off)[1].as_ref().unwrap().tag, None);
        let open = Found {
            pinhole: Some(address),
            ..found
        };
        assert_eq!(links(&open)[1].as_ref().unwrap().tag, Some(Tag::Upnp));
    }

    #[test]
    fn local_is_the_default_route_address_without_a_tag() {
        let local = links(&idle())[2].clone().unwrap();
        assert_eq!(
            (local.path, local.tag, local.card, local.copy),
            (Path::Local, None, None, true)
        );
        assert_eq!(local.url(), some("http://192.168.0.10:8787"));
        let offline = Found {
            local_ipv4: None,
            ..idle()
        };
        let local = links(&offline)[2].clone().unwrap();
        assert_eq!((local.address, local.copy), (None, false));
    }

    #[test]
    fn urls() {
        let public = Found {
            public_address: some("me.duckdns.org"),
            port: 9000,
            ..idle()
        };
        assert_eq!(ipv4_of(&public).url(), some("http://me.duckdns.org:9000"));
        let stun = Found {
            stun: Some(v4("203.0.113.9")),
            ..idle()
        };
        assert_eq!(ipv4_of(&stun).url(), some("http://203.0.113.9:8787"));
    }

    #[test]
    fn each_card_s_button() {
        assert_eq!(Card::PortClosed.action(), Some(CardAction::SettingsPort));
        assert_eq!(Card::NoUpnp.action(), Some(CardAction::SettingsPublicAddress));
        assert_eq!(Card::Cgnat.action(), None);
    }

    #[test]
    fn cgnat_ranges() {
        for address in [
            "10.0.0.0",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.255.1",
            "100.64.0.0",
            "100.127.255.255",
        ] {
            assert!(is_cgnat(v4(address)), "{address}");
        }
        for address in [
            "9.255.255.255",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.0",
            "198.51.100.1",
            "8.8.8.8",
        ] {
            assert!(!is_cgnat(v4(address)), "{address}");
        }
    }

    #[test]
    fn addresses_the_internet_reaches() {
        for text in [
            "203.0.113.7",
            "8.8.8.8",
            "100.128.0.1",
            "192.0.1.1",
            "198.17.255.255",
            "198.20.0.1",
            "223.255.255.255",
        ] {
            assert!(is_public(v4(text)), "{text}");
        }
        for text in [
            "0.0.0.0",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.1.1",
            "192.0.0.2",
            "198.18.0.1",
            "198.19.255.255",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
        ] {
            assert!(!is_public(v4(text)), "{text}");
        }
    }

    #[test]
    fn public_addresses() {
        for text in [
            "203.0.113.9",
            "me.duckdns.org",
            "My-Home.example.com",
            "x",
            "a1.b2.c3",
            &format!("{}.com", "a".repeat(63)),
        ] {
            assert!(valid_public_address(text), "{text}");
        }
        for text in [
            "",
            "1.2.3",
            "999.1.1.1",
            "1.2.3.4.5",
            "2001:db8::1",
            "http://me.duckdns.org",
            "me.duckdns.org:8787",
            "me.duckdns.org/",
            "me..org",
            ".me.org",
            "me.org.",
            "-me.org",
            "me-.org",
            "me org",
            "mé.org",
            &format!("{}.com", "a".repeat(64)),
            &["abc"; 64].join("."),
        ] {
            assert!(!valid_public_address(text), "{text}");
        }
    }
}
