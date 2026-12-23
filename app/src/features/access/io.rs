//! Access: the executor. The PC's addresses and the port read for a gathering, the router's check
//! and the STUN lookup on their threads, the clipboard, and the rows.

use std::fmt;

use slint::Global as _;

use super::logic::{Command, Event, Net};
use super::ui;
use crate::core::Msg;
use crate::features::Shared;
use crate::features::live::router;
use crate::ui::{Prefs, Stream};

/// What the PC says of its addresses and of `port`; while the live's server holds the port
/// (`bound`), its bind already said it is free.
pub fn net(port: u16, bound: bool) -> Net {
    Net {
        port_held: !bound && !platform::net::port_free(port),
        local_ipv4: platform::net::local_ipv4(),
        global_ipv6: platform::net::global_ipv6(),
    }
}

/// The clipboard's thread, started at the first Copy.
#[derive(Default)]
pub struct Io {
    clipboard: Option<platform::Clipboard>,
}

impl fmt::Debug for Io {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Io")
            .field("clipboard", &self.clipboard.is_some())
            .finish()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::Show { row, port } => {
                ui::show_row(&shared.ui.app, &row, port);
                shared.request_redraw();
            }
            Command::CheckRouter { port, pc } => {
                let proxy = shared.proxy.clone();
                let started = router::check(port, pc, move |router| {
                    let _ = proxy.send_event(Msg::Access(Event::RouterChecked { port, router }));
                });
                if !started {
                    return vec![Event::CheckFailed];
                }
            }
            Command::LookUp => {
                let proxy = shared.proxy.clone();
                let spawned = std::thread::Builder::new().name("stun".into()).spawn(move || {
                    let address = ::live::stun::public_ipv4();
                    let _ = proxy.send_event(Msg::Access(Event::Stun(address)));
                });
                if let Err(e) = spawned {
                    log::warn!("access: no thread for the lookup: {e}");
                    return vec![Event::LookupFailed];
                }
            }
            Command::Copy(url) => {
                let clipboard = self.clipboard.get_or_insert_with(platform::Clipboard::start);
                if let Err(e) = clipboard.set_text(url) {
                    log::warn!("access: link not copied: {e}");
                } else {
                    let stream = Stream::get(&shared.ui.app);
                    stream.set_link_copies(stream.get_link_copies().wrapping_add(1));
                    shared.request_redraw();
                }
            }
            Command::OpenSettings(row) => {
                ui::open_streaming_settings(&shared.ui.app, row);
                shared.request_redraw();
            }
            Command::ShowPassword(password) => Stream::get(&shared.ui.app).set_password(password.as_str().into()),
            Command::ShowPort(port) => Prefs::get(&shared.ui.app).set_streaming_port(i32::from(port)),
            Command::ShowPublicAddress(address) => {
                Prefs::get(&shared.ui.app).set_public_address(address.as_str().into());
            }
        }
        Vec::new()
    }
}
