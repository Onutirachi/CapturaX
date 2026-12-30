# Contract: Router During a Live

`app/src/features/live/router.rs` and `crates/live/src/upnp.rs` (FR-018 to FR-022).

## Choice

1. The search is sent twice, 300 ms apart, each time to the default gateway first, when its address is a local one, then
   to the multicast address; the answer may come from any address. Every answer within 2 s is taken; a description
   asked for by then has 3 s to come.
2. Order: the default gateway; then connected (`Connected` or `Up`) with a public address; connected; any other.
3. When the default gateway answers and can map ports, nothing more is asked.
4. A router that lists several connections (IP and PPP) is used through the best of them, in the order of rule 2.
5. An answer from another address is still used when the gateway gave none.

## Keeping

| Event | Action |
|---|---|
| no router answered | search again every 60 s |
| an opening refused, or no answer | ask again every 60 s |
| 718, at the start or at a renewal | ask who has the port: this PC with the same port, **made**; another, **conflict**; no entry or no answer, **refused** |
| two asks in a row, of either opening, with no answer at the control address | searched again, at most once every 60 s; the same address, none, or a router that is neither at the same IP nor the gateway: as it was; another address: both openings are made there, the old ones stay recorded and are tried again |
| conflict | asked again every 60 s too: the other may leave |
| 718 for this PC's own mapping | **made**, asked again every 60 s: the router did not renew it, so it may end |
| a renewal with no answer | as it was, asked again every 60 s |
| a renewal refused | told, asked again every 60 s; closed at the end too |
| IPv6's renewal refused, for any reason but no answer | asked for anew in the same step: the same id is the old opening, extended, and never closed; with another id the old one is forgotten after 704 or 606, else closed with the openings left; not made, the old one is kept and tried again |
| the router has no IPv6 firewall service | not asked again; IPv6 not confirmed |
| IPv6's opening refused, or no answer | asked whether its firewall is on: off, no tag; on or not known, IPv6 not confirmed |
| no router, or no thread to ask it on, with UPnP on | IPv6 not confirmed |
| the PC's IPv4 changed | close the port, search again (the same gateway address may be another network's), map it; IPv6's opening stays |
| the PC's IPv6 changed | close the old opening, make the new one; the port stays |
| the default gateway changed | close both, search again, make both |
| no address or no gateway for a moment | nothing, until there is one; the same as before: nothing |
| no IPv4 at Go live | told as no router; searched when there is one |
| an old opening not closed (refused, 714 included, or no answer) | stays recorded; tried again each time the port is asked for and at the end, a port only while still mapped to the old address |
| end of the live | close everything made |
| an earlier run's opening, at the start | closed if still the PC's it was made for; no answer or refused: kept, tried 5 times 60 s apart and at the next start; an IPv6 one answered with 606 or 704 is forgotten |

Each change tells the state once. An opening is recorded for the cleanup before the state is told, as today.
Address changes arrive with every gathering of Access, one each 30 s at least, so within 60 s. The PC an old opening belongs to is
asked before each removal, the first included.

## Lookup

1. Made at today's moments, now also when the router gave an address; never with a Public address set.
2. Once per showing and per live, after the router's answer, not at each 30 s gathering. A live's is made again at a
   showing only when it gave nothing; not made when the router's own address is already a shared one.
3. It fails: nothing changes, an address looked up before included.
4. The PC's IPv4 or gateway changed: the router's answer and the address looked up are forgotten, and so is the answer of a
   lookup under way. The router gives another internet address than before: only the address looked up. Looked up again
   at once while the link shows, else at the next showing or Copy link (constitution V: no lookup outside its moments).

## Rules to test

A simulated router each: two routers with the wrong one first; one that answers at the third search; one that
refuses twice; 718 with each of the three answers; a new IPv4; a new IPv6; an address gone and back; both
addresses equal, different, unknown. After every one the simulated routers hold no opening.
