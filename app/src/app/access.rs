//! The Stream panel's Access category (direct link T035, FR-012 to FR-014): what is found about
//! the PC gathered when Access shows, at Go live and every 30 s during a live, the **Link** row
//! built from it (app/src/stream_panel.rs), the choice saved as `live.link`, Copy and the card's
//! **Settings**.
//!
//! The STUN lookup (constitution V) runs on a thread of its own, only when Access shows or a
//! live starts and only when the settings give no Public address; the router (UPnP) comes with
//! US3 (T056): until then no router answers.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use ::live::links::{Card, CardAction, Found};
use settings::LiveLink;
use slint::{Global, ModelRc, SharedString, VecModel};

use super::streamer::StreamingRow;
use super::{App, UserEvent};
use crate::stream_panel::{LinkRow, link_row, picked_link};
use crate::ui::{Stream, StreamCategory};

/// How often a live gathers again (FR-013, research R12).
const REGATHER: Duration = Duration::from_secs(30);

/// A change in the Access category.
#[derive(Debug, Clone, Copy)]
pub enum AccessUi {
    /// The panel opened or closed, or its category changed.
    Shown,
    /// A path picked in the **Link** control, by its index.
    Path(usize),
    /// **Copy**, or the footer's **Copy link**.
    Copy,
    /// The card's **Settings**.
    Settings,
}

/// What Access knows.
#[derive(Default)]
pub struct Access {
    found: Found,
    /// A STUN lookup runs.
    looking: bool,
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
            AccessUi::Copy => self.copy_link(),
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
    /// `lookup` the STUN lookup when the settings give no Public address.
    pub(super) fn gather_access(&mut self, lookup: bool) {
        let settings = self.store.get();
        let public = settings.streaming.public_address.trim().to_owned();
        let port = settings.streaming.port;
        // While the live's server holds the port, the bind already said it is free.
        let held = !self.live_server_bound() && !platform::net::port_free(port);
        let found = &mut self.access.found;
        found.public_address = (!public.is_empty()).then_some(public);
        found.upnp_enabled = settings.streaming.upnp;
        found.port = port;
        found.port_held_elsewhere = held;
        found.local_ipv4 = platform::net::local_ipv4();
        // The IPv6 path and the router come with US3 (T053, T056).
        found.global_ipv6 = None;
        found.router = None;
        if lookup && found.public_address.is_none() && !self.access.looking {
            self.look_up_ipv4();
        }
        self.show_access();
    }

    /// The port or the Public address changed: what Access shows follows, with the lookup only
    /// while it shows.
    pub(super) fn access_settings_changed(&mut self) {
        if self.access_shown() || self.access.next.is_some() {
            let lookup = self.access_shown();
            self.gather_access(lookup);
        }
    }

    /// The STUN lookup on its own thread; the answer comes back as [`UserEvent::Stun`].
    fn look_up_ipv4(&mut self) {
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("stun".into()).spawn(move || {
            let address = ::live::stun::public_ipv4();
            let _ = proxy.send_event(UserEvent::Stun(address));
        });
        match spawned {
            Ok(_) => self.access.looking = true,
            Err(e) => log::warn!("access: no thread for the lookup: {e}"),
        }
    }

    /// The lookup's answer.
    pub(super) fn stun_answered(&mut self, address: Option<Ipv4Addr>) {
        self.access.looking = false;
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
        let row = link_row(&self.access.found, settings.live.link, self.access.looking);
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
        stream.set_link_port(i32::from(self.access.found.port));
        self.access.row = Some(row);
        self.request_redraw();
    }

    /// Copy and **Copy link** (FR-012): the chosen link on the clipboard, when it can be copied.
    fn copy_link(&mut self) {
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
        }
    }

    /// A live started (its port bound): gather with the lookup, then every 30 s.
    pub(super) fn access_live_started(&mut self, now: Instant) {
        self.access.next = Some(now + REGATHER);
        self.gather_access(true);
    }

    /// The live ended: no more gathering, and the port is checked again.
    pub(super) fn access_live_ended(&mut self) {
        self.access.next = None;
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
