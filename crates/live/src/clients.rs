//! Who a limit counts (contracts/server-limits.md): an IPv4 client by its address, an IPv6 one by
//! its /64 network, since a site has at least one /64 (RFC 6177) and each device in it as many
//! addresses as it wants. Mastodon counts its clients the same way.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::time::Instant;

/// The most clients a table remembers.
pub(crate) const MAX_CLIENTS: usize = 4096;

/// An IPv4 address, or an IPv6 /64 network as its first address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Client(IpAddr);

impl Client {
    /// The client behind `address`. An IPv4 address written as IPv6 (`::ffff:a.b.c.d`, how the
    /// dual-stack listener gives it) is the IPv4 client.
    pub const fn of(address: IpAddr) -> Self {
        Self(match address.to_canonical() {
            IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & (!0 << 64))),
            v4 => v4,
        })
    }
}

/// Makes room in `table` for `client`; a full table drops the idle record unused the longest.
/// `idle_since`: when a record was last used, `None` while it is in use. False when every record is
/// in use.
pub(crate) fn make_room<T>(
    table: &mut HashMap<Client, T>,
    client: Client,
    idle_since: impl Fn(&T) -> Option<Instant>,
) -> bool {
    if table.len() < MAX_CLIENTS || table.contains_key(&client) {
        return true;
    }
    let oldest = table
        .iter()
        .filter_map(|(client, record)| Some((idle_since(record)?, *client)))
        .min_by_key(|(since, _)| *since);
    match oldest {
        Some((_, client)) => table.remove(&client).is_some(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn client(address: &str) -> Client {
        Client::of(address.parse().unwrap())
    }

    #[test]
    fn an_ipv6_client_is_its_64_network() {
        assert_eq!(client("2001:db8:1:2::1"), client("2001:db8:1:2:ffff:ffff:ffff:ffff"));
        assert_ne!(client("2001:db8:1:2::1"), client("2001:db8:1:3::1"));
    }

    #[test]
    fn an_ipv4_client_is_its_address_however_it_is_written() {
        assert_eq!(client("::ffff:192.0.2.1"), client("192.0.2.1"));
        assert_ne!(client("::ffff:192.0.2.1"), client("::ffff:192.0.2.2"));
        assert_ne!(client("192.0.2.1"), client("192.0.2.2"));
    }

    #[test]
    fn a_full_table_drops_the_idle_record_unused_the_longest() {
        let start = Instant::now();
        let nth = |i: usize| Client::of(IpAddr::V6(Ipv6Addr::from_bits((i as u128) << 64)));
        // The first two are in use; the third is the oldest idle one.
        let mut table: HashMap<Client, Option<Instant>> = (0..MAX_CLIENTS)
            .map(|i| (nth(i), (i >= 2).then(|| start + Duration::from_millis(i as u64))))
            .collect();
        assert!(make_room(&mut table, nth(5), |since| *since));
        assert_eq!(table.len(), MAX_CLIENTS, "a known client needs no room");

        let new = nth(MAX_CLIENTS);
        assert!(make_room(&mut table, new, |since| *since));
        assert_eq!(table.len(), MAX_CLIENTS - 1);
        assert!(!table.contains_key(&nth(2)));
        table.insert(new, None);

        table.values_mut().for_each(|since| *since = None);
        assert!(!make_room(&mut table, nth(2), |since| *since), "all in use");
        assert_eq!(table.len(), MAX_CLIENTS);
    }
}
