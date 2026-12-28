//! The Stream panel's Access category (direct link T035, FR-012 to FR-014; code structure T039):
//! what is found about the PC gathered when Access shows, at Go live and every 30 s during a live,
//! the **Link** row built from it ([`link_row`]), the choice saved as `live.link`, Copy and the
//! card's **Settings**; the **Viewer limit** (FR-017) and the **Password** (FR-018); the settings'
//! Streaming rows (FR-030), whose changes Access follows.
//!
//! The router is asked first (UPnP, T056): when Access shows before a live, by a check that opens
//! nothing; during a live, by the thread that keeps its openings (the live's). The STUN lookup
//! (constitution V) runs on a thread of its own, only when Access shows, the dock popover's Copy
//! link needs the address (FR-002) or a live starts, once each time, and never when the settings give
//! it. A router's public address does not spare it: another NAT may stand before the router
//! (compatibility FR-021).
//!
//! What the logic reads of the system comes with each event ([`Input`]): whether Access shows,
//! whether the live's server holds the port, and, when the event gathers ([`Access::wants_net`]),
//! the PC's addresses and whether another program holds the port.

use core::net::Ipv4Addr;
use std::borrow::Cow;
use std::time::{Duration, Instant};

use ::live::links::{Card, CardAction, Found, Mapping, Path, RouterFound, Tag, is_public, links};
use settings::{LiveLink, Settings};

use crate::core::{Apply, Ctx, Logic, Note, Out};
use crate::features::live::router;

/// How often a live gathers again (FR-013, research R12).
const REGATHER: Duration = Duration::from_secs(30);

/// A Streaming row the settings open lit (FR-013, FR-033): its `Prefs.streaming-flag`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingRow {
    Port = 0,
    PublicAddress = 1,
}

/// Whether the Public address field takes `text` (direct link FR-030): empty (no address), or an
/// IPv4 address or a host name by the link rules that the settings file also reads back (it wants a
/// dot in a name).
pub fn public_address_valid(text: &str) -> bool {
    text.is_empty() || (::live::links::valid_public_address(text) && settings::is_public_address(text))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The Stream panel opened or closed, or its category changed.
    Shown,
    /// A path picked in the **Link** control, by its index.
    Path(usize),
    /// The dock's Live popover opened.
    Popover,
    /// **Copy**, or the footer's or the popover's **Copy link**.
    Copy,
    /// The card's **Settings**.
    Settings,
    /// An event notice's **Settings** (FR-033): the settings on Streaming with the Port row lit.
    PortAsked,
    /// A **Viewer limit** picked, by its index in [`settings::LIVE_VIEWER_LIMITS`].
    ViewerLimit(usize),
    /// The **Password** field's text, at each edit.
    Password(String),
    /// The settings' Port, 1024–65535 (FR-030).
    Port(u16),
    /// The settings' UPnP switch (FR-030).
    Upnp(bool),
    /// The settings' Public address, trimmed: empty or valid ([`public_address_valid`]).
    PublicAddress(String),
    /// The live's port was bound, or refused: gathered, the lookup waiting for the router (FR-013);
    /// or shown closed.
    LiveBound(bool),
    /// The live opens its router (`true`), or has none to ask: then the lookup is made now.
    RouterStarted(bool),
    /// What the live's router says now.
    RouterFound(router::State),
    /// The live's server closed: the live ended.
    ServerClosed,
    /// What the router says before a live on `port`; none without a router.
    RouterChecked { port: u16, router: Option<RouterFound> },
    /// The check found no thread to run on.
    CheckFailed,
    /// The STUN lookup's answer.
    Stun(Option<Ipv4Addr>),
    /// The lookup found no thread to run on.
    LookupFailed,
    /// The next gathering during a live came.
    Tick,
}

/// An event with what was read of the system as it was handled.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub event: Event,
    /// The Stream panel is open on Access.
    pub shown: bool,
    /// The live's server holds the port.
    pub bound: bool,
    /// The PC's side, read when the event gathers ([`Access::wants_net`]).
    pub net: Option<Net>,
}

/// What the PC says of its addresses and the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    /// Another program holds the port (never while the live's server holds it: its bind already
    /// said it is free).
    pub port_held: bool,
    pub pc: router::Addresses,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// The **Link** row on the panel, with the port the settings' card names.
    Show { row: LinkRow, port: u16 },
    /// Asks the router what a live on `port` would find, answered [`Event::RouterChecked`] from its
    /// thread, or [`Event::CheckFailed`] at once.
    CheckRouter { port: u16, pc: Ipv4Addr },
    /// The STUN lookup on its own thread, answered [`Event::Stun`], or [`Event::LookupFailed`] at
    /// once.
    LookUp,
    /// The link on the clipboard; the panel's copy count goes up when it is.
    Copy(String),
    /// The settings on Streaming with this row lit, in place of the Stream panel.
    OpenSettings(StreamingRow),
    /// The Password field shows its text cut to the limit.
    ShowPassword(String),
    /// The settings' Port row shows the port taken.
    ShowPort(u16),
    /// The settings' Public address row shows the address taken.
    ShowPublicAddress(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Link(LiveLink),
    ViewerLimit(u32),
    Password(String),
    Port(u16),
    Upnp(bool),
    PublicAddress(String),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match self {
            Self::Link(link) => settings.live.link = *link,
            Self::ViewerLimit(limit) => settings.live.viewer_limit = *limit,
            Self::Password(password) => settings.live.password.clone_from(password),
            Self::Port(port) => settings.streaming.port = *port,
            Self::Upnp(upnp) => settings.streaming.upnp = *upnp,
            Self::PublicAddress(address) => settings.streaming.public_address.clone_from(address),
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

/// One event's handling: what it returns, the settings as its own edits left them, and what was
/// read with it.
struct Step<'a> {
    outs: Outs,
    settings: Cow<'a, Settings>,
    shown: bool,
    bound: bool,
    net: Option<Net>,
}

impl Step<'_> {
    fn save(&mut self, edit: Edit) {
        edit.apply(self.settings.to_mut());
        self.outs.push(Out::Save(edit));
    }
}

/// What Access knows.
#[derive(Debug, Default)]
pub struct Access {
    found: Found,
    /// A STUN lookup runs.
    looking: bool,
    /// The lookup of this showing, or of this live, was made.
    looked: bool,
    /// The network changed while the lookup ran: its answer may be the old one's.
    stale: bool,
    /// The PC's IPv4 and gateway that what was found belongs to; the last ones known.
    network: (Option<Ipv4Addr>, Option<Ipv4Addr>),
    /// The internet address the router last gave on this network.
    external: Option<Ipv4Addr>,
    /// The last lookup gave no address; before one is made the address is only not known yet.
    lookup_failed: bool,
    /// **Copy link** was asked before the address was known: copied when the check ends (FR-002).
    copy_waits: bool,
    /// The router is being asked, before a live.
    checking: bool,
    /// The live's router has not answered yet.
    live_waits: bool,
    /// The UPnP switch as the live started with it: a change waits for the next live.
    live_upnp: Option<bool>,
    /// The next gathering during a live.
    next: Option<Instant>,
    /// The row shown, for a pick and Copy.
    row: Option<LinkRow>,
}

impl Logic for Access {
    type Event = Input;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, input: Input, ctx: &Ctx) -> Outs {
        let Input {
            event,
            shown,
            bound,
            net,
        } = input;
        let mut s = Step {
            outs: Vec::new(),
            settings: Cow::Borrowed(ctx.settings),
            shown,
            bound,
            net,
        };
        match event {
            Event::Shown => {
                if shown {
                    // A live's own lookup is made again only when it gave nothing.
                    self.looked &= bound && self.found.stun.is_some();
                    self.gather(true, &mut s);
                }
            }
            Event::Path(index) => {
                if let Some(link) = self.row.as_ref().and_then(|row| picked_link(row, index)) {
                    s.save(Edit::Link(link));
                }
                self.show(&mut s);
            }
            // The port, the settings and the PC's addresses may have changed since; nothing is
            // asked outside the PC until Copy link is.
            Event::Popover => self.gather(false, &mut s),
            Event::Copy => {
                if self.row.as_ref().is_some_and(|row| row.unknown) {
                    self.copy_waits = true;
                    self.gather(true, &mut s);
                } else {
                    self.put_link(&mut s);
                }
            }
            Event::PortAsked => s.outs.push(Out::Do(Command::OpenSettings(StreamingRow::Port))),
            Event::Settings => {
                let action = self
                    .row
                    .as_ref()
                    .and_then(|row| row.card)
                    .and_then(|card| card.action());
                match action {
                    Some(CardAction::SettingsPort) => s.outs.push(Out::Do(Command::OpenSettings(StreamingRow::Port))),
                    Some(CardAction::SettingsPublicAddress) => {
                        s.outs.push(Out::Do(Command::OpenSettings(StreamingRow::PublicAddress)));
                    }
                    None => {}
                }
            }
            Event::ViewerLimit(index) => {
                if let Some(&limit) = settings::LIVE_VIEWER_LIMITS.get(index) {
                    s.save(Edit::ViewerLimit(limit));
                    // It changes no stream, so it never waits for Apply (FR-017).
                    s.outs.push(Out::Tell(Note::ViewerLimitPicked(limit)));
                }
            }
            Event::Password(text) => {
                // Saved as typed, so Go live never misses it; a running live keeps the one it
                // started with (FR-006). The pending changes follow.
                let password = settings::cut_password(&text);
                if password != text {
                    s.outs.push(Out::Do(Command::ShowPassword(password.clone())));
                }
                s.save(Edit::Password(password));
                s.outs.push(Out::Tell(Note::LiveChoicesChanged));
            }
            Event::Port(port) => {
                s.save(Edit::Port(port));
                s.outs.push(Out::Do(Command::ShowPort(port)));
                self.settings_changed(&mut s);
            }
            Event::Upnp(upnp) => {
                s.save(Edit::Upnp(upnp));
                self.settings_changed(&mut s);
            }
            Event::PublicAddress(address) => {
                s.outs.push(Out::Do(Command::ShowPublicAddress(address.clone())));
                s.save(Edit::PublicAddress(address));
                self.settings_changed(&mut s);
            }
            // Gathered now, then every 30 s; the lookup follows the router (`RouterStarted`).
            Event::LiveBound(true) => {
                self.next = Some(ctx.now + REGATHER);
                self.live_upnp = Some(s.settings.streaming.upnp);
                self.looked = false;
                // Not known before the router answers.
                self.found.ipv6_unconfirmed = false;
                self.gather(false, &mut s);
            }
            Event::LiveBound(false) => self.gather(false, &mut s),
            Event::RouterStarted(asked) => {
                self.live_waits = asked;
                if !asked {
                    self.found.router = None;
                    // With UPnP off, no tag shows it.
                    self.found.ipv6_unconfirmed = true;
                    self.look_up(&mut s);
                }
                self.show(&mut s);
            }
            // Its first answer brings the lookup; the later ones do not (FR-013), unless Access shows
            // and the internet address changed.
            Event::RouterFound(state) => {
                let changed = self.router_said(state.router);
                self.found.pinhole = state.pinhole;
                self.found.ipv6_unconfirmed = state.ipv6_unconfirmed;
                if std::mem::take(&mut self.live_waits) || (changed && shown) {
                    self.look_up(&mut s);
                }
                self.show(&mut s);
            }
            // No more gathering, and the port is checked again. The port it had open can be opened
            // again.
            Event::ServerClosed => {
                self.next = None;
                self.live_upnp = None;
                self.live_waits = false;
                self.found.pinhole = None;
                self.found.ipv6_unconfirmed = false;
                if let Some(router) = &mut self.found.router
                    && router.mapping == Mapping::Made
                {
                    router.mapping = Mapping::Possible;
                }
                self.gather(false, &mut s);
            }
            Event::RouterChecked { port, router } => self.router_checked(port, router, &mut s),
            Event::CheckFailed => {
                self.checking = false;
                self.look_up(&mut s);
            }
            Event::Stun(address) => {
                self.looking = false;
                if std::mem::take(&mut self.stale) {
                    log::info!("access: lookup left out: the network changed meanwhile");
                    if shown || self.copy_waits {
                        self.look_up(&mut s);
                    }
                } else {
                    self.lookup_failed = address.is_none();
                    match address {
                        Some(address) => log::info!("access: lookup gave {address}"),
                        None => log::info!("access: lookup gave no address"),
                    }
                    // A failure leaves what was known (compatibility FR-021).
                    self.found.stun = address.or(self.found.stun);
                }
                self.show(&mut s);
            }
            Event::LookupFailed => {
                self.looking = false;
                self.stale = false;
                self.lookup_failed = true;
                self.show(&mut s);
            }
            // During a live, every 30 s: gathered again without the lookup (FR-013), unless Access
            // shows and the network changed; its router's openings follow the addresses (compatibility FR-020).
            Event::Tick => {
                if self.next.is_some_and(|at| ctx.now >= at) {
                    self.next = Some(ctx.now + REGATHER);
                    self.gather(false, &mut s);
                }
            }
        }
        s.outs
    }

    fn next_wake(&self) -> Option<Instant> {
        self.next
    }
}

impl Access {
    /// Whether `event` gathers, so the PC's side is read with it: then the port whose holder is
    /// read, the one the settings have once the event's own edit is made.
    pub fn wants_net(&self, event: &Event, shown: bool, now: Instant, settings: &Settings) -> Option<u16> {
        let gathers = match event {
            Event::Shown => shown,
            Event::Copy => self.row.as_ref().is_some_and(|row| row.unknown),
            Event::Port(_) | Event::Upnp(_) | Event::PublicAddress(_) => shown || self.next.is_some(),
            Event::Tick => self.next.is_some_and(|at| now >= at),
            Event::Popover | Event::LiveBound(_) | Event::ServerClosed | Event::RouterChecked { .. } => true,
            Event::Path(_)
            | Event::Settings
            | Event::PortAsked
            | Event::ViewerLimit(_)
            | Event::Password(_)
            | Event::RouterStarted(_)
            | Event::RouterFound(_)
            | Event::CheckFailed
            | Event::Stun(_)
            | Event::LookupFailed => false,
        };
        gathers.then_some(match event {
            Event::Port(port) => *port,
            _ => settings.streaming.port,
        })
    }

    /// Gathers what Access shows (FR-013): the settings, the PC's addresses, the port, and with
    /// `lookup` (Access shown) the router before a live and the STUN lookup, when the settings give
    /// no Public address.
    fn gather(&mut self, lookup: bool, s: &mut Step) {
        let Some(net) = s.net else {
            log::error!("access: gathered without the PC's addresses");
            return;
        };
        let streaming = &s.settings.streaming;
        let public = streaming.public_address.trim().to_owned();
        let port = streaming.port;
        let changed = self.network_changed(&net.pc);
        let lookup = lookup || (changed && s.bound && s.shown);
        let found = &mut self.found;
        found.public_address = (!public.is_empty()).then_some(public);
        found.upnp_enabled = self.live_upnp.unwrap_or(streaming.upnp);
        found.port = port;
        found.port_held_elsewhere = net.port_held;
        found.local_ipv4 = net.pc.ipv4;
        found.global_ipv6 = net.pc.ipv6;
        let no_ipv6 = found.global_ipv6.is_none();
        let local = found.local_ipv4.filter(|_| found.upnp_enabled);
        if (lookup || self.copy_waits) && found.public_address.is_none() {
            match local {
                // The live's own thread asks the router.
                _ if s.bound => self.look_up(s),
                Some(pc) => self.check_router(port, pc, s),
                None => self.look_up(s),
            }
        }
        // The choice disappears while chosen (FR-015).
        if no_ipv6 && s.settings.live.link == LiveLink::Ipv6 {
            log::info!("access: no global IPv6 address: IPv4 chosen");
            s.save(Edit::Link(LiveLink::Ipv4));
        }
        self.show(s);
        // Every address this side saw, so that the openings' thread sees the same changes and tells the
        // router's answer again after each (compatibility FR-019, FR-020).
        if self.live_upnp == Some(true) {
            s.outs.push(Out::Tell(Note::PcAddresses(net.pc)));
        }
    }

    /// Whether the PC is on another network than what was found belongs to: then that is forgotten.
    /// An address gone for a moment changes nothing, as for the live's openings (`Keeping::follow`).
    fn network_changed(&mut self, pc: &router::Addresses) -> bool {
        let Some(ipv4) = pc.ipv4 else {
            return false;
        };
        let new = (Some(ipv4), pc.gateway.or(self.network.1));
        let old = std::mem::replace(&mut self.network, new);
        let changed = old.0.is_some() && (old.0 != new.0 || (old.1.is_some() && old.1 != new.1));
        if changed {
            log::info!("access: the PC's network changed: addresses forgotten");
            self.found.router = None;
            self.external = None;
            self.forget_lookup();
        }
        changed
    }

    /// Takes what the router says. True when its internet address is another one than before: it
    /// connected again, and the address looked up before is forgotten.
    fn router_said(&mut self, router: Option<RouterFound>) -> bool {
        self.found.router = router;
        let external = router.and_then(|r| r.external).filter(|a| !a.is_unspecified());
        let changed = external.is_some_and(|new| self.external.replace(new).is_some_and(|old| old != new));
        if changed {
            self.forget_lookup();
        }
        changed
    }

    fn forget_lookup(&mut self) {
        self.found.stun = None;
        self.lookup_failed = false;
        self.looked = false;
        self.stale = self.looking;
    }

    /// Asks the router what a live on `port` would find; the lookup follows its answer.
    fn check_router(&mut self, port: u16, pc: Ipv4Addr, s: &mut Step) {
        if self.checking {
            return;
        }
        self.checking = true;
        s.outs.push(Out::Do(Command::CheckRouter { port, pc }));
    }

    /// The check's answer. One for another port, or that a live or the UPnP switch overtook, is left
    /// out.
    fn router_checked(&mut self, port: u16, router: Option<RouterFound>, s: &mut Step) {
        self.checking = false;
        if s.bound {
            self.show(s);
        } else if port != self.found.port || !self.found.upnp_enabled {
            if s.shown || self.copy_waits {
                self.gather(true, s);
            }
        } else {
            self.router_said(router);
            self.look_up(s);
            self.show(s);
        }
    }

    /// The STUN lookup, once per showing and per live, after the router's answer. Not with a Public
    /// address set, nor when the router's own address already shows a shared one (CGNAT).
    fn look_up(&mut self, s: &mut Step) {
        let found = &self.found;
        let shared = found
            .router
            .filter(|_| found.upnp_enabled)
            .and_then(|r| r.external)
            .is_some_and(|a| !a.is_unspecified() && !is_public(a));
        let set = !s.settings.streaming.public_address.trim().is_empty();
        if set || shared || self.live_waits || self.looked || self.looking {
            return;
        }
        self.looked = true;
        self.looking = true;
        s.outs.push(Out::Do(Command::LookUp));
    }

    /// The port, the UPnP switch or the Public address changed: what Access shows follows, with the
    /// lookup only while it shows. Before a live, what the router said is asked again.
    fn settings_changed(&mut self, s: &mut Step) {
        if !s.bound {
            self.found.router = None;
        }
        self.lookup_failed = false;
        // One that gave nothing is made again.
        self.looked &= self.found.stun.is_some();
        if s.shown || self.next.is_some() {
            self.gather(s.shown, s);
        }
    }

    /// The **Link** row on the panel.
    fn show(&mut self, s: &mut Step) {
        let checking = self.looking || self.checking || self.live_waits;
        let row = link_row(&self.found, s.settings.live.link, checking || !self.lookup_failed);
        s.outs.push(Out::Do(Command::Show {
            row: row.clone(),
            port: self.found.port,
        }));
        let ready = row.copy || !checking;
        self.row = Some(row);
        if ready && std::mem::take(&mut self.copy_waits) {
            self.put_link(s);
        }
    }

    /// The chosen link on the clipboard, when it can be copied (FR-012).
    fn put_link(&mut self, s: &mut Step) {
        if let Some(row) = self.row.as_ref().filter(|row| row.copy) {
            s.outs.push(Out::Do(Command::Copy(row.url.clone())));
        }
    }
}

/// The Access category's **Link** row (FR-012 to FR-014): the segmented control's paths, the
/// chosen one, the field's link and its tag, card and Copy. The tag and the card are codes the
/// panel turns into its texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRow {
    /// The paths the control offers, in its order: IPv4, IPv6 when the PC has one, Local network.
    pub paths: Vec<LiveLink>,
    /// The chosen path's index in `paths`.
    pub current: usize,
    /// `http://<address>:<port>`; empty while the address is unknown ("IPv4 unknown").
    pub url: String,
    pub tag: LinkTag,
    pub card: Option<Card>,
    pub copy: bool,
    /// The address is not known yet: a check may still find it.
    pub unknown: bool,
}

/// The tag beside the field, as the panel shows it (FR-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTag {
    None = 0,
    Upnp = 1,
    Cgnat = 2,
    PortClosed = 3,
    /// The amber one: the address is known, the port may need forwarding (IPv4) or no router let
    /// inbound IPv6 in.
    NoUpnpKnown = 4,
    /// The red one: the address is unknown.
    NoUpnp = 5,
    /// The amber one: the router's address is not the one looked up.
    MaybeCgnat = 6,
}

/// The **Link** row from what was found and `live.link`. A saved path that is not offered (IPv6
/// without a global address) shows IPv4. While the IPv4 address is still unknown and its lookup has
/// not answered (`unanswered`: under way, or not made yet), the field shows no tag and no card: the
/// answer decides them.
pub fn link_row(found: &Found, chosen: LiveLink, unanswered: bool) -> LinkRow {
    let links = links(found);
    let paths: Vec<LiveLink> = links
        .iter()
        .flatten()
        .map(|link| match link.path {
            Path::Ipv4 => LiveLink::Ipv4,
            Path::Ipv6 => LiveLink::Ipv6,
            Path::Local => LiveLink::Local,
        })
        .collect();
    let current = paths.iter().position(|path| *path == chosen).unwrap_or(0);
    let Some(link) = links.into_iter().flatten().nth(current) else {
        return LinkRow {
            paths,
            current,
            url: String::new(),
            tag: LinkTag::None,
            card: None,
            copy: false,
            unknown: false,
        };
    };
    let url = link.url().unwrap_or_default();
    let pending = unanswered && url.is_empty() && link.path == Path::Ipv4;
    let tag = match link.tag {
        _ if pending => LinkTag::None,
        None => LinkTag::None,
        Some(Tag::Upnp) => LinkTag::Upnp,
        Some(Tag::Cgnat) => LinkTag::Cgnat,
        Some(Tag::MaybeCgnat) => LinkTag::MaybeCgnat,
        Some(Tag::PortClosed) => LinkTag::PortClosed,
        Some(Tag::NoUpnp { known: true }) => LinkTag::NoUpnpKnown,
        Some(Tag::NoUpnp { known: false }) => LinkTag::NoUpnp,
    };
    LinkRow {
        paths,
        current,
        url,
        tag,
        card: link.card.filter(|_| !pending),
        copy: link.copy,
        unknown: pending,
    }
}

/// The path at `index` of the row's control, to save as `live.link`.
pub fn picked_link(row: &LinkRow, index: usize) -> Option<LiveLink> {
    row.paths.get(index).copied()
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;
    use crate::core::{Facts, Os};

    fn found() -> Found {
        Found {
            upnp_enabled: true,
            port: 8787,
            local_ipv4: Some("192.168.0.10".parse().unwrap()),
            ..Found::default()
        }
    }

    #[test]
    fn link_row_shows_the_stun_address_with_the_amber_tag() {
        let found = Found {
            stun: Some("203.0.113.7".parse().unwrap()),
            ..found()
        };
        let row = link_row(&found, LiveLink::Ipv4, false);
        assert_eq!(row.paths, vec![LiveLink::Ipv4, LiveLink::Local]);
        assert_eq!(row.current, 0);
        assert_eq!(row.url, "http://203.0.113.7:8787");
        assert_eq!(row.tag, LinkTag::NoUpnpKnown);
        assert_eq!(row.card, None);
        assert!(row.copy);
    }

    #[test]
    fn link_row_without_an_address_is_unknown_with_its_card() {
        let row = link_row(&found(), LiveLink::Ipv4, false);
        assert_eq!(row.url, "");
        assert_eq!(row.tag, LinkTag::NoUpnp);
        assert_eq!(row.card, Some(Card::NoUpnp));
        assert!(!row.copy && !row.unknown);
    }

    #[test]
    fn link_row_waits_for_the_lookup_before_its_tag_and_card() {
        let row = link_row(&found(), LiveLink::Ipv4, true);
        assert_eq!(row.url, "");
        assert_eq!(row.tag, LinkTag::None);
        assert_eq!(row.card, None);
        assert!(!row.copy && row.unknown);
        // A known address keeps its state while a new lookup runs.
        let held = Found {
            port_held_elsewhere: true,
            stun: Some("203.0.113.7".parse().unwrap()),
            ..found()
        };
        let row = link_row(&held, LiveLink::Ipv4, true);
        assert_eq!(row.tag, LinkTag::PortClosed);
        assert_eq!(row.card, Some(Card::PortClosed));
        assert!(!row.unknown);
        // Only the IPv4 address is looked up.
        let offline = Found {
            local_ipv4: None,
            ..Found::default()
        };
        let row = link_row(&offline, LiveLink::Local, true);
        assert!(!row.copy && !row.unknown);
    }

    #[test]
    fn link_row_public_address_has_no_tag() {
        let found = Found {
            public_address: Some("me.example.org".into()),
            ..found()
        };
        let row = link_row(&found, LiveLink::Ipv4, true);
        assert_eq!(row.url, "http://me.example.org:8787");
        assert_eq!(row.tag, LinkTag::None);
        assert!(row.copy);
    }

    #[test]
    fn link_row_local_network_and_a_missing_ipv6() {
        let row = link_row(&found(), LiveLink::Local, false);
        assert_eq!(row.current, 1);
        assert_eq!(row.url, "http://192.168.0.10:8787");
        assert_eq!(row.tag, LinkTag::None);
        assert!(row.copy);
        // IPv6 saved but not offered: IPv4 shows.
        assert_eq!(link_row(&found(), LiveLink::Ipv6, false).current, 0);
        let with_ipv6 = Found {
            global_ipv6: Some("2001:db8::1".parse().unwrap()),
            ..found()
        };
        let row = link_row(&with_ipv6, LiveLink::Ipv6, false);
        assert_eq!(row.paths, vec![LiveLink::Ipv4, LiveLink::Ipv6, LiveLink::Local]);
        assert_eq!(row.url, "http://[2001:db8::1]:8787");
        assert_eq!(picked_link(&row, 2), Some(LiveLink::Local));
        assert_eq!(picked_link(&row, 3), None);
    }

    #[test]
    fn link_row_upnp_off_hides_the_tag() {
        let found = Found {
            upnp_enabled: false,
            stun: Some("203.0.113.7".parse().unwrap()),
            ..found()
        };
        let row = link_row(&found, LiveLink::Ipv4, false);
        assert_eq!(row.tag, LinkTag::None);
        assert!(row.copy);
    }

    #[test]
    fn the_public_address_field_takes_what_the_file_reads_back() {
        for text in ["", "203.0.113.7", "me.duckdns.org", "my-pc.example.com"] {
            assert!(public_address_valid(text), "{text}");
        }
        // A name without a dot, a URL, a port, IPv6, a bad label or a numeric last label.
        for text in [
            "localhost",
            "http://me.duckdns.org",
            "me.duckdns.org:8787",
            "2001:db8::1",
            "-me.duckdns.org",
            "1.2.3.4.5",
            "me..org",
        ] {
            assert!(!public_address_valid(text), "{text}");
        }
    }

    /// Access driven as the router drives it: the settings take its edits, and the PC's side is
    /// read when the event wants it.
    struct Run {
        access: Access,
        settings: Settings,
        shown: bool,
        bound: bool,
        net: Net,
        now: Instant,
        /// The ports read for the events that gathered.
        read: Vec<u16>,
    }

    impl Run {
        fn new() -> Self {
            Self {
                access: Access::default(),
                settings: Settings::default(),
                shown: true,
                bound: false,
                net: Net {
                    port_held: false,
                    pc: router::Addresses {
                        ipv4: Some("192.168.0.10".parse().unwrap()),
                        ipv6: None,
                        gateway: Some("192.168.0.1".parse().unwrap()),
                    },
                },
                now: Instant::now(),
                read: Vec::new(),
            }
        }

        fn send(&mut self, event: Event) -> Outs {
            let port = self.access.wants_net(&event, self.shown, self.now, &self.settings);
            self.read.extend(port);
            let facts = Facts::default();
            let ctx = Ctx {
                now: self.now,
                wall: SystemTime::now(),
                settings: &self.settings,
                facts: &facts,
                os: Os::Windows,
            };
            let input = Input {
                event,
                shown: self.shown,
                bound: self.bound,
                net: port.map(|_| self.net),
            };
            let outs = self.access.handle(input, &ctx);
            for out in &outs {
                if let Out::Save(edit) = out {
                    edit.apply(&mut self.settings);
                }
            }
            outs
        }
    }

    /// The commands among `outs`, by name, and the notes.
    fn names(outs: &Outs) -> Vec<&'static str> {
        outs.iter()
            .map(|out| match out {
                Out::Do(Command::Show { .. }) => "show",
                Out::Do(Command::CheckRouter { .. }) => "check",
                Out::Do(Command::LookUp) => "lookup",
                Out::Do(Command::Copy(_)) => "copy",
                Out::Do(Command::OpenSettings(_)) => "settings",
                Out::Do(Command::ShowPassword(_)) => "password",
                Out::Do(Command::ShowPort(_)) => "port",
                Out::Do(Command::ShowPublicAddress(_)) => "address",
                Out::Save(_) => "save",
                Out::Tell(_) => "tell",
            })
            .collect()
    }

    /// The row the last `Show` among `outs` carries.
    fn shown_row(outs: &Outs) -> LinkRow {
        outs.iter()
            .rev()
            .find_map(|out| match out {
                Out::Do(Command::Show { row, .. }) => Some(row.clone()),
                _ => None,
            })
            .expect("a row shown")
    }

    #[test]
    fn access_shown_asks_the_router_then_the_lookup_and_copies_when_found() {
        let mut run = Run::new();
        // Hidden: nothing is read or shown.
        run.shown = false;
        assert!(run.send(Event::Shown).is_empty());
        assert!(run.read.is_empty());
        run.shown = true;
        let outs = run.send(Event::Shown);
        assert_eq!(names(&outs), ["check", "show"]);
        assert_eq!(
            outs[0],
            Out::Do(Command::CheckRouter {
                port: 8787,
                pc: "192.168.0.10".parse().unwrap()
            })
        );
        assert!(shown_row(&outs).unknown);
        // Copy before the address is known waits; shown again, the check is not asked twice.
        let outs = run.send(Event::Copy);
        assert_eq!(names(&outs), ["show"]);
        // No router: the lookup; its answer shows the link and copies it.
        let outs = run.send(Event::RouterChecked {
            port: 8787,
            router: None,
        });
        assert_eq!(names(&outs), ["lookup", "show"]);
        let outs = run.send(Event::Stun(Some("203.0.113.7".parse().unwrap())));
        assert_eq!(names(&outs), ["show", "copy"]);
        assert_eq!(outs[1], Out::Do(Command::Copy("http://203.0.113.7:8787".into())));
        // Copy now copies at once, and reads nothing.
        run.read.clear();
        assert_eq!(names(&run.send(Event::Copy)), ["copy"]);
        assert!(run.read.is_empty());
    }

    #[test]
    fn a_check_or_a_lookup_without_a_thread_ends_unknown() {
        let mut run = Run::new();
        run.send(Event::Shown);
        // The check's thread did not start: the lookup instead; its own did not either.
        assert_eq!(names(&run.send(Event::CheckFailed)), ["lookup"]);
        let outs = run.send(Event::LookupFailed);
        let row = shown_row(&outs);
        assert!(!row.unknown && !row.copy);
        assert_eq!(row.tag, LinkTag::NoUpnp);
        // A lookup without an address ends the same.
        let mut run = Run::new();
        run.settings.streaming.upnp = false;
        assert_eq!(names(&run.send(Event::Shown)), ["lookup", "show"]);
        assert!(!shown_row(&run.send(Event::Stun(None))).unknown);
    }

    #[test]
    fn a_check_for_another_port_gathers_again() {
        let mut run = Run::new();
        run.send(Event::Shown);
        // The port changes while the check runs: shown again, not asked twice.
        assert_eq!(names(&run.send(Event::Port(9000))), ["save", "port", "show"]);
        assert_eq!(run.read.last(), Some(&9000));
        // The answer for the old port asks again for the new one.
        let outs = run.send(Event::RouterChecked {
            port: 8787,
            router: None,
        });
        assert_eq!(
            outs[0],
            Out::Do(Command::CheckRouter {
                port: 9000,
                pc: "192.168.0.10".parse().unwrap()
            })
        );
        // Hidden, an answer for another port is left out.
        run.shown = false;
        run.send(Event::Port(9100));
        assert!(
            run.send(Event::RouterChecked {
                port: 8787,
                router: None
            })
            .is_empty()
        );
    }

    #[test]
    fn a_live_gathers_every_30_s_and_follows_its_router() {
        let mut run = Run::new();
        run.shown = false;
        run.bound = true;
        let start = run.now;
        let outs = run.send(Event::LiveBound(true));
        assert_eq!(names(&outs), ["show", "tell"]);
        assert_eq!(run.access.next_wake(), Some(start + REGATHER));
        // The live asks its router: the lookup waits for its first answer, then not again.
        assert_eq!(names(&run.send(Event::RouterStarted(true))), ["show"]);
        let state = router::State {
            router: None,
            pinhole: None,
            ipv6_unconfirmed: true,
        };
        assert_eq!(names(&run.send(Event::RouterFound(state))), ["lookup", "show"]);
        run.send(Event::Stun(Some("203.0.113.7".parse().unwrap())));
        assert_eq!(names(&run.send(Event::RouterFound(state))), ["show"]);
        // A tick before the time does nothing; at it, gathered again without the lookup.
        run.read.clear();
        assert!(run.send(Event::Tick).is_empty());
        run.now = start + REGATHER;
        let outs = run.send(Event::Tick);
        assert_eq!(names(&outs), ["show", "tell"]);
        assert!(matches!(&outs[1], Out::Tell(Note::PcAddresses(pc)) if *pc == run.net.pc));
        assert_eq!(run.read, [8787]);
        assert_eq!(run.access.next_wake(), Some(start + REGATHER * 2));
        // Another live, without a router to ask, looks up at once.
        run.send(Event::LiveBound(true));
        assert_eq!(names(&run.send(Event::RouterStarted(false))), ["lookup", "show"]);
        // The end: no more ticks, the port checked again.
        run.send(Event::Stun(Some("203.0.113.7".parse().unwrap())));
        run.bound = false;
        run.net.port_held = true;
        let outs = run.send(Event::ServerClosed);
        assert_eq!(run.access.next_wake(), None);
        assert_eq!(shown_row(&outs).tag, LinkTag::PortClosed);
        // A refused port shows it closed.
        assert_eq!(names(&run.send(Event::LiveBound(false))), ["show"]);
    }

    #[test]
    fn the_live_s_upnp_switch_holds_until_its_end() {
        let mut run = Run::new();
        run.settings.streaming.upnp = true;
        run.bound = true;
        run.send(Event::LiveBound(true));
        let outs = run.send(Event::Upnp(false));
        assert_eq!(names(&outs)[0], "save");
        assert!(run.access.found.upnp_enabled, "the live started with UPnP on");
        run.bound = false;
        run.send(Event::ServerClosed);
        assert!(!run.access.found.upnp_enabled);
    }

    #[test]
    fn a_path_picked_is_saved_and_ipv6_gone_falls_back_to_ipv4() {
        let mut run = Run::new();
        run.net.pc.ipv6 = Some("2001:db8::1".parse().unwrap());
        run.settings.streaming.public_address = "me.example.org".into();
        run.send(Event::Shown);
        let outs = run.send(Event::Path(1));
        assert_eq!(outs[0], Out::Save(Edit::Link(LiveLink::Ipv6)));
        assert_eq!(shown_row(&outs).current, 1);
        // An index past the paths saves nothing.
        assert_eq!(names(&run.send(Event::Path(5))), ["show"]);
        // The address goes: IPv4 is saved and shown.
        run.net.pc.ipv6 = None;
        let outs = run.send(Event::Popover);
        assert_eq!(outs[0], Out::Save(Edit::Link(LiveLink::Ipv4)));
        assert_eq!(shown_row(&outs).current, 0);
        assert_eq!(run.settings.live.link, LiveLink::Ipv4);
    }

    #[test]
    fn the_viewer_limit_and_the_password_are_saved_and_told() {
        let mut run = Run::new();
        let limit = settings::LIVE_VIEWER_LIMITS[1];
        assert_eq!(
            run.send(Event::ViewerLimit(1)),
            [
                Out::Save(Edit::ViewerLimit(limit)),
                Out::Tell(Note::ViewerLimitPicked(limit))
            ]
        );
        assert!(run.send(Event::ViewerLimit(usize::MAX)).is_empty());
        assert_eq!(
            run.send(Event::Password("secret".into())),
            [
                Out::Save(Edit::Password("secret".into())),
                Out::Tell(Note::LiveChoicesChanged)
            ]
        );
        // Past the limit: cut, and the field shows the cut text.
        let long = "x".repeat(settings::LIVE_PASSWORD_MAX + 1);
        let cut = settings::cut_password(&long);
        assert_ne!(cut, long);
        assert_eq!(
            run.send(Event::Password(long)),
            [
                Out::Do(Command::ShowPassword(cut.clone())),
                Out::Save(Edit::Password(cut)),
                Out::Tell(Note::LiveChoicesChanged)
            ]
        );
    }

    #[test]
    fn the_card_s_settings_open_the_row_it_names() {
        let mut run = Run::new();
        // No card yet: nothing.
        assert!(run.send(Event::Settings).is_empty());
        run.net.port_held = true;
        run.access.found.stun = Some("203.0.113.7".parse().unwrap());
        run.send(Event::Shown);
        assert_eq!(
            run.send(Event::Settings),
            [Out::Do(Command::OpenSettings(StreamingRow::Port))]
        );
    }

    #[test]
    fn a_notice_s_settings_open_the_port_row() {
        let mut run = Run::new();
        assert_eq!(
            run.send(Event::PortAsked),
            [Out::Do(Command::OpenSettings(StreamingRow::Port))]
        );
    }

    #[test]
    fn the_streaming_rows_are_saved_and_access_follows_them() {
        let mut run = Run::new();
        run.send(Event::Shown);
        run.send(Event::CheckFailed);
        run.send(Event::LookupFailed);
        // A Public address: shown, saved, and the link is the address, with no lookup.
        let outs = run.send(Event::PublicAddress("me.example.org".into()));
        assert_eq!(names(&outs), ["address", "save", "show"]);
        assert_eq!(shown_row(&outs).url, "http://me.example.org:8787");
        // A port, read with its own number.
        let outs = run.send(Event::Port(9000));
        assert_eq!(names(&outs), ["save", "port", "show"]);
        assert_eq!(run.read.last(), Some(&9000));
        assert_eq!(shown_row(&outs).url, "http://me.example.org:9000");
        // The address cleared: the router is asked again.
        let outs = run.send(Event::PublicAddress(String::new()));
        assert!(names(&outs).contains(&"check"));
    }

    fn v4(text: &str) -> Ipv4Addr {
        text.parse().unwrap()
    }

    /// A router that gives `external` and can open the port.
    fn routed(external: &str) -> Option<RouterFound> {
        Some(RouterFound {
            external: Some(v4(external)),
            mapping: Mapping::Possible,
        })
    }

    fn checked(external: &str) -> Event {
        Event::RouterChecked {
            port: 8787,
            router: routed(external),
        }
    }

    fn told(external: &str) -> Event {
        Event::RouterFound(router::State {
            router: routed(external),
            pinhole: None,
            ipv6_unconfirmed: false,
        })
    }

    /// A live whose router and lookup both gave `203.0.113.7`.
    fn live(shown: bool) -> Run {
        let mut run = Run::new();
        run.shown = shown;
        run.bound = true;
        run.send(Event::LiveBound(true));
        run.send(Event::RouterStarted(true));
        assert_eq!(names(&run.send(told("203.0.113.7"))), ["lookup", "show"]);
        run.send(Event::Stun(Some(v4("203.0.113.7"))));
        run
    }

    fn tick(run: &mut Run) -> Outs {
        run.now += REGATHER;
        run.send(Event::Tick)
    }

    #[test]
    fn the_lookup_is_made_once_per_showing_also_with_the_router_s_address() {
        let mut run = Run::new();
        run.send(Event::Shown);
        let outs = run.send(checked("203.0.113.7"));
        assert_eq!(names(&outs), ["lookup", "show"]);
        // The router's link does not wait for it, and its failure changes nothing.
        let row = shown_row(&outs);
        assert!(row.copy);
        assert_eq!(shown_row(&run.send(Event::Stun(None))), row);
        run.send(Event::Shown);
        assert_eq!(names(&run.send(checked("203.0.113.7"))), ["lookup", "show"]);
        run.send(Event::Stun(Some(v4("203.0.113.7"))));
        // Checked again in the same showing (another setting): not looked up again.
        run.send(Event::Upnp(true));
        assert_eq!(names(&run.send(checked("203.0.113.7"))), ["show"]);
        // The next showing asks again; a failure then keeps the address.
        run.send(Event::Shown);
        assert_eq!(names(&run.send(checked("203.0.113.7"))), ["lookup", "show"]);
        run.send(Event::Stun(None));
        assert_eq!(run.access.found.stun, Some(v4("203.0.113.7")));
    }

    #[test]
    fn no_lookup_with_a_public_address_or_a_shared_one_on_the_router() {
        let mut run = Run::new();
        run.send(Event::Shown);
        assert_eq!(names(&run.send(checked("100.64.0.1"))), ["show"]);
        // The Public address is set in the settings, Access hidden, while the router is asked.
        for answer in [checked("203.0.113.7"), Event::CheckFailed] {
            let mut run = Run::new();
            run.send(Event::Shown);
            run.shown = false;
            run.send(Event::PublicAddress("me.example.org".into()));
            assert!(!names(&run.send(answer)).contains(&"lookup"));
        }
        let mut run = Run::new();
        run.settings.streaming.public_address = "me.example.org".into();
        run.bound = true;
        run.send(Event::LiveBound(true));
        run.send(Event::RouterStarted(true));
        assert_eq!(names(&run.send(told("203.0.113.7"))), ["show"]);
    }

    #[test]
    fn a_live_looks_up_once() {
        let mut run = live(true);
        assert_eq!(names(&run.send(told("203.0.113.7"))), ["show"]);
        assert_eq!(names(&run.send(Event::Shown)), ["show", "tell"]);
        assert_eq!(names(&tick(&mut run)), ["show", "tell"]);
    }

    #[test]
    fn a_lookup_that_differs_from_the_router_shows_the_amber_cgnat() {
        let mut run = Run::new();
        run.send(Event::Shown);
        assert_eq!(shown_row(&run.send(checked("203.0.113.7"))).tag, LinkTag::Upnp);
        let row = shown_row(&run.send(Event::Stun(Some(v4("198.51.100.4")))));
        assert_eq!((row.tag, row.card, row.copy), (LinkTag::MaybeCgnat, None, true));
        assert_eq!(row.url, "http://203.0.113.7:8787");
        // The router connected again with the other one: nothing to compare until the next lookup.
        assert_eq!(shown_row(&run.send(checked("198.51.100.4"))).tag, LinkTag::Upnp);
    }

    #[test]
    fn ipv6_no_router_confirmed_is_told_only_during_a_live_with_upnp() {
        let ipv6 = "2001:db8::1".parse().unwrap();
        let start = |upnp| {
            let mut run = Run::new();
            run.settings.streaming.upnp = upnp;
            run.settings.live.link = LiveLink::Ipv6;
            run.net.pc.ipv6 = Some(ipv6);
            assert_eq!(shown_row(&run.send(Event::Shown)).tag, LinkTag::None);
            run.bound = true;
            assert_eq!(shown_row(&run.send(Event::LiveBound(true))).tag, LinkTag::None);
            run
        };
        let state = |pinhole: Option<core::net::Ipv6Addr>, ipv6_unconfirmed| {
            Event::RouterFound(router::State {
                router: routed("203.0.113.7"),
                pinhole,
                ipv6_unconfirmed,
            })
        };
        let mut run = start(true);
        // Nothing before the router answers about IPv6; nothing either with its firewall off.
        assert_eq!(shown_row(&run.send(Event::RouterStarted(true))).tag, LinkTag::None);
        assert_eq!(shown_row(&run.send(state(None, false))).tag, LinkTag::None);
        let row = shown_row(&run.send(state(None, true)));
        assert_eq!((row.tag, row.card, row.copy), (LinkTag::NoUpnpKnown, None, true));
        assert_eq!(shown_row(&run.send(state(Some(ipv6), false))).tag, LinkTag::Upnp);
        run.send(state(None, true));
        run.bound = false;
        assert_eq!(shown_row(&run.send(Event::ServerClosed)).tag, LinkTag::None);
        // No thread to ask a router on; then UPnP off in the settings.
        assert_eq!(
            shown_row(&start(true).send(Event::RouterStarted(false))).tag,
            LinkTag::NoUpnpKnown
        );
        assert_eq!(
            shown_row(&start(false).send(Event::RouterStarted(false))).tag,
            LinkTag::None
        );
    }

    #[test]
    fn a_network_changed_during_a_live_forgets_the_addresses() {
        // Hidden: nothing is asked outside until the link shows or is copied.
        let mut run = live(false);
        run.net.pc.ipv4 = Some(v4("192.168.1.20"));
        let outs = tick(&mut run);
        assert_eq!(names(&outs), ["show", "tell"]);
        assert!(shown_row(&outs).unknown);
        assert_eq!(names(&run.send(Event::Copy)), ["lookup", "show", "tell"]);
        let outs = run.send(Event::Stun(Some(v4("198.51.100.4"))));
        assert_eq!(outs[1], Out::Do(Command::Copy("http://198.51.100.4:8787".into())));
        // Shown: looked up at once, and the new router's address does not ask again.
        let mut run = live(true);
        run.net.pc.gateway = Some(v4("192.168.0.254"));
        assert_eq!(names(&tick(&mut run)), ["lookup", "show", "tell"]);
        run.send(Event::Stun(Some(v4("198.51.100.4"))));
        assert_eq!(names(&run.send(told("198.51.100.4"))), ["show"]);
        // A new IPv6, and an address gone for a moment, change nothing.
        run.net.pc.ipv6 = Some("2001:db8::1".parse().unwrap());
        assert_eq!(names(&tick(&mut run)), ["show", "tell"]);
        let pc = run.net.pc;
        for away in [
            router::Addresses { ipv4: None, ..pc },
            router::Addresses { gateway: None, ..pc },
        ] {
            run.net.pc = away;
            assert_eq!(names(&tick(&mut run)), ["show", "tell"]);
            run.net.pc = pc;
            assert_eq!(names(&tick(&mut run)), ["show", "tell"]);
        }
        assert_eq!(run.access.found.stun, Some(v4("198.51.100.4")));
    }

    /// A VPN that comes and goes between two ticks, seen only by an opened popover.
    #[test]
    fn a_change_seen_outside_the_tick_reaches_the_openings_too() {
        let mut run = live(false);
        let home = run.net.pc;
        run.net.pc.ipv4 = Some(v4("10.8.0.2"));
        let outs = run.send(Event::Popover);
        assert!(run.access.found.router.is_none());
        assert!(outs.contains(&Out::Tell(Note::PcAddresses(run.net.pc))));
        run.net.pc = home;
        assert!(tick(&mut run).contains(&Out::Tell(Note::PcAddresses(home))));
    }

    #[test]
    fn a_lookup_the_network_change_overtook_is_left_out() {
        let mut run = Run::new();
        run.bound = true;
        run.send(Event::LiveBound(true));
        assert_eq!(names(&run.send(Event::RouterStarted(false))), ["lookup", "show"]);
        run.net.pc.ipv4 = Some(v4("192.168.1.20"));
        assert!(!names(&tick(&mut run)).contains(&"lookup"));
        assert_eq!(
            names(&run.send(Event::Stun(Some(v4("203.0.113.7"))))),
            ["lookup", "show"]
        );
        assert_eq!(run.access.found.stun, None);
        let outs = run.send(Event::Stun(Some(v4("198.51.100.4"))));
        assert_eq!(shown_row(&outs).url, "http://198.51.100.4:8787");
    }

    #[test]
    fn a_router_that_connected_again_forgets_the_address_looked_up() {
        let mut run = live(false);
        assert_eq!(names(&run.send(told("198.51.100.4"))), ["show"]);
        assert_eq!(run.access.found.stun, None);
        let mut run = live(true);
        assert_eq!(names(&run.send(told("198.51.100.4"))), ["lookup", "show"]);
    }
}
