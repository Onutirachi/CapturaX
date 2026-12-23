//! The Stream panel's Access category (direct link T035, FR-012 to FR-014): what is found about
//! the PC gathered when Access shows, at Go live and every 30 s during a live, the **Link** row
//! built from it ([`link_row`]), the choice saved as `live.link`, Copy and the card's
//! **Settings**; the **Viewer limit** (FR-017) and the **Password** (FR-018).
//!
//! The router is asked first (UPnP, T056): when Access shows before a live, by a check that opens
//! nothing; during a live, by the thread that keeps its openings
//! (app/src/features/live/router.rs). The STUN lookup (constitution V) runs on a thread of its own,
//! only when Access shows, the dock popover's Copy link needs the address (FR-002) or a live
//! starts, and only when neither the settings nor the router give it.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use ::live::links::{Card, CardAction, Found, Mapping, Path, RouterFound, Tag, links};
use settings::LiveLink;
use slint::{Global, ModelRc, SharedString, VecModel};

use super::streamer::StreamingRow;
use super::{App, UserEvent};
use crate::features::live::router;
use crate::ui::{Stream, StreamCategory};

/// How often a live gathers again (FR-013, research R12).
const REGATHER: Duration = Duration::from_secs(30);

/// A change in the Access category.
#[derive(Debug, Clone)]
pub enum AccessUi {
    /// The panel opened or closed, or its category changed.
    Shown,
    /// A path picked in the **Link** control, by its index.
    Path(usize),
    /// The dock's Live popover opened.
    Popover,
    /// **Copy**, or the footer's or the popover's **Copy link**.
    Copy,
    /// The card's **Settings**.
    Settings,
    /// A **Viewer limit** picked, by its index in [`settings::LIVE_VIEWER_LIMITS`].
    ViewerLimit(usize),
    /// The **Password** field's text, at each edit.
    Password(String),
}

/// What Access knows.
#[derive(Default)]
pub struct Access {
    found: Found,
    /// A STUN lookup runs.
    looking: bool,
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
    /// The clipboard's thread, started at the first Copy.
    clipboard: Option<platform::Clipboard>,
}

impl App {
    /// Access shows: the Stream panel is open on it.
    fn access_shown(&self) -> bool {
        self.ui.app.get_stream_open() && Stream::get(&self.ui.app).get_category() == StreamCategory::Access
    }

    pub(super) fn access_ui(&mut self, ui: AccessUi) {
        match ui {
            AccessUi::Shown => {
                if self.access_shown() {
                    self.gather_access(true);
                }
            }
            AccessUi::Path(index) => {
                let picked = self.access.row.as_ref().and_then(|row| picked_link(row, index));
                if let Some(link) = picked {
                    self.store.update(|s| s.live.link = link);
                }
                self.show_access();
            }
            // The port, the settings and the PC's addresses may have changed since; nothing is
            // asked outside the PC until Copy link is.
            AccessUi::Popover => self.gather_access(false),
            AccessUi::Copy => self.copy_link(),
            AccessUi::ViewerLimit(index) => {
                if let Some(&limit) = settings::LIVE_VIEWER_LIMITS.get(index) {
                    self.store.update(|s| s.live.viewer_limit = limit);
                    // It changes no stream, so it never waits for Apply (FR-017).
                    self.live_set_viewer_limit(limit);
                }
            }
            AccessUi::Password(text) => {
                // Saved as typed, so Go live never misses it; a running live keeps the one it
                // started with (FR-006).
                let password = settings::cut_password(&text);
                if password != text {
                    Stream::get(&self.ui.app).set_password(password.as_str().into());
                }
                self.store.update(|s| s.live.password = password);
            }
            AccessUi::Settings => {
                let action = self
                    .access
                    .row
                    .as_ref()
                    .and_then(|row| row.card)
                    .and_then(|card| card.action());
                match action {
                    Some(CardAction::SettingsPort) => self.open_streaming_settings(StreamingRow::Port),
                    Some(CardAction::SettingsPublicAddress) => {
                        self.open_streaming_settings(StreamingRow::PublicAddress)
                    }
                    None => {}
                }
            }
        }
    }

    /// Gathers what Access shows (FR-013): the settings, the PC's addresses, the port, and with
    /// `lookup` (Access shown) the router before a live and the STUN lookup, when the settings give
    /// no Public address.
    pub(super) fn gather_access(&mut self, lookup: bool) {
        let settings = self.store.get();
        let public = settings.streaming.public_address.trim().to_owned();
        let port = settings.streaming.port;
        // While the live's server holds the port, the bind already said it is free.
        let held = !self.live_server_bound() && !platform::net::port_free(port);
        let found = &mut self.access.found;
        found.public_address = (!public.is_empty()).then_some(public);
        found.upnp_enabled = self.access.live_upnp.unwrap_or(settings.streaming.upnp);
        found.port = port;
        found.port_held_elsewhere = held;
        found.local_ipv4 = platform::net::local_ipv4();
        found.global_ipv6 = platform::net::global_ipv6();
        let no_ipv6 = found.global_ipv6.is_none();
        let looked_up = found.stun.is_some();
        let local = found.local_ipv4.filter(|_| found.upnp_enabled);
        if (lookup || self.access.copy_waits) && found.public_address.is_none() {
            match local {
                // The live's own thread asks the router, and the lookup's answer is not asked again.
                _ if self.live_server_bound() => {
                    if !looked_up {
                        self.look_up_unknown();
                    }
                }
                Some(pc) => self.check_router(port, pc),
                None => self.look_up_ipv4(),
            }
        }
        // The choice disappears while chosen (FR-015).
        if no_ipv6 && settings.live.link == LiveLink::Ipv6 {
            log::info!("access: no global IPv6 address: IPv4 chosen");
            self.store.update(|s| s.live.link = LiveLink::Ipv4);
        }
        self.show_access();
    }

    /// Asks the router what a live on `port` would find; the lookup follows when it gives no
    /// address.
    fn check_router(&mut self, port: u16, pc: Ipv4Addr) {
        if self.access.checking {
            return;
        }
        let proxy = self.proxy.clone();
        self.access.checking = router::check(port, pc, move |router| {
            let _ = proxy.send_event(UserEvent::RouterChecked { port, router });
        });
        if !self.access.checking {
            self.look_up_ipv4();
        }
    }

    /// The check's answer. One for another port, or that a live or the UPnP switch overtook, is left
    /// out.
    pub(super) fn router_checked(&mut self, port: u16, router: Option<RouterFound>) {
        self.access.checking = false;
        if self.live_server_bound() {
            self.show_access();
        } else if port != self.access.found.port || !self.access.found.upnp_enabled {
            if self.access_shown() || self.access.copy_waits {
                self.gather_access(true);
            }
        } else {
            self.access.found.router = router;
            self.look_up_unknown();
            self.show_access();
        }
    }

    /// The live opens its router (`asked`), or has none to ask: then the lookup is made now.
    pub(super) fn access_live_router(&mut self, asked: bool) {
        self.access.live_waits = asked;
        if !asked {
            self.access.found.router = None;
            self.look_up_unknown();
        }
        self.show_access();
    }

    /// What the live's router says: its first answer brings the lookup when it gives no address;
    /// the later ones do not (FR-013).
    pub(super) fn access_router_state(&mut self, state: router::State) {
        self.access.found.router = state.router;
        self.access.found.pinhole = state.pinhole;
        if std::mem::take(&mut self.access.live_waits) {
            self.look_up_unknown();
        }
        self.show_access();
    }

    /// The lookup, unless the settings or the router already give the address.
    fn look_up_unknown(&mut self) {
        let found = &self.access.found;
        let from_router = found.router.filter(|_| found.upnp_enabled).and_then(|r| r.external);
        let known = found.public_address.is_some() || from_router.is_some_and(|a| !a.is_unspecified());
        if !known && !self.access.live_waits {
            self.look_up_ipv4();
        }
    }

    /// The port, the UPnP switch or the Public address changed: what Access shows follows, with the
    /// lookup only while it shows. Before a live, what the router said is asked again.
    pub(super) fn access_settings_changed(&mut self) {
        if !self.live_server_bound() {
            self.access.found.router = None;
        }
        self.access.lookup_failed = false;
        if self.access_shown() || self.access.next.is_some() {
            let lookup = self.access_shown();
            self.gather_access(lookup);
        }
    }

    /// The STUN lookup on its own thread; the answer comes back as [`UserEvent::Stun`].
    fn look_up_ipv4(&mut self) {
        if self.access.looking {
            return;
        }
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("stun".into()).spawn(move || {
            let address = ::live::stun::public_ipv4();
            let _ = proxy.send_event(UserEvent::Stun(address));
        });
        match spawned {
            Ok(_) => self.access.looking = true,
            Err(e) => {
                log::warn!("access: no thread for the lookup: {e}");
                self.access.lookup_failed = true;
            }
        }
    }

    /// The lookup's answer.
    pub(super) fn stun_answered(&mut self, address: Option<Ipv4Addr>) {
        self.access.looking = false;
        self.access.lookup_failed = address.is_none();
        match address {
            Some(address) => log::info!("access: lookup gave {address}"),
            None => log::info!("access: lookup gave no address"),
        }
        self.access.found.stun = address;
        self.show_access();
    }

    /// The **Link** row on the panel.
    pub(super) fn show_access(&mut self) {
        let settings = self.store.get();
        let checking = self.access.looking || self.access.checking || self.access.live_waits;
        let row = link_row(
            &self.access.found,
            settings.live.link,
            checking || !self.access.lookup_failed,
        );
        let stream = Stream::get(&self.ui.app);
        let paths: Vec<i32> = row
            .paths
            .iter()
            .map(|path| match path {
                LiveLink::Ipv4 => 0,
                LiveLink::Ipv6 => 1,
                LiveLink::Local => 2,
            })
            .collect();
        stream.set_link_paths(ModelRc::new(VecModel::from(paths)));
        stream.set_link_path(i32::try_from(row.current).unwrap_or(0));
        stream.set_link_url(SharedString::from(row.url.as_str()));
        stream.set_link_tag(row.tag as i32);
        stream.set_link_card(match row.card {
            None => 0,
            Some(Card::Cgnat) => 1,
            Some(Card::PortClosed) => 2,
            Some(Card::NoUpnp) => 3,
        });
        stream.set_link_copy(row.copy);
        stream.set_link_unknown(row.unknown);
        stream.set_link_port(i32::from(self.access.found.port));
        let ready = row.copy || !checking;
        self.access.row = Some(row);
        self.request_redraw();
        if ready && std::mem::take(&mut self.access.copy_waits) {
            self.put_link();
        }
    }

    /// Copy and **Copy link** (FR-012): the chosen link on the clipboard, when it can be copied;
    /// with its address not known yet, after the check (FR-002).
    fn copy_link(&mut self) {
        if self.access.row.as_ref().is_some_and(|row| row.unknown) {
            self.access.copy_waits = true;
            self.gather_access(true);
        } else {
            self.put_link();
        }
    }

    /// The chosen link on the clipboard, when it can be copied.
    fn put_link(&mut self) {
        let Some(url) = self
            .access
            .row
            .as_ref()
            .filter(|row| row.copy)
            .map(|row| row.url.clone())
        else {
            return;
        };
        let clipboard = self.access.clipboard.get_or_insert_with(platform::Clipboard::start);
        if let Err(e) = clipboard.set_text(url) {
            log::warn!("access: link not copied: {e}");
            return;
        }
        let stream = Stream::get(&self.ui.app);
        stream.set_link_copies(stream.get_link_copies().wrapping_add(1));
        self.request_redraw();
    }

    /// A live started (its port bound): gather now, then every 30 s; the lookup follows the router
    /// ([`Self::access_live_router`]).
    pub(super) fn access_live_started(&mut self, now: Instant) {
        self.access.next = Some(now + REGATHER);
        self.access.live_upnp = Some(self.store.get().streaming.upnp);
        self.gather_access(false);
    }

    /// The live ended: no more gathering, and the port is checked again. The port it had open can be
    /// opened again.
    pub(super) fn access_live_ended(&mut self) {
        self.access.next = None;
        self.access.live_upnp = None;
        self.access.live_waits = false;
        self.access.found.pinhole = None;
        if let Some(router) = &mut self.access.found.router
            && router.mapping == Mapping::Made
        {
            router.mapping = Mapping::Possible;
        }
        self.gather_access(false);
    }

    pub(super) fn access_wake(&self) -> Option<Instant> {
        self.access.next
    }

    /// During a live, every 30 s: gathered again without the lookup (FR-013).
    pub(super) fn tick_access(&mut self, now: Instant) {
        if self.access.next.is_some_and(|at| now >= at) {
            self.access.next = Some(now + REGATHER);
            self.gather_access(false);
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
    /// The amber one: the address is known (STUN), the port may need forwarding.
    NoUpnpKnown = 4,
    /// The red one: the address is unknown.
    NoUpnp = 5,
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
    use super::*;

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
}
