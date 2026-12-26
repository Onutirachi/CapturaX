//! Access's interface: the Stream panel's Access category (direct link FR-012 to FR-018) and the
//! settings' Streaming rows (FR-030). Each callback only turns the action into an event (code
//! structure FR-009); the panel's opening and its categories are the live's callbacks, which tell
//! Access too.

use settings::Settings;
use slint::{Global as _, ModelRc, SharedString, VecModel};

use super::logic::{Event, LinkRow, StreamingRow, public_address_valid};
use crate::core::{Msg, Proxy};
use crate::ui::{AppWindow, Category, Prefs, Stream, StreamCategory};
use ::live::links::Card;
use settings::LiveLink;

/// Access shows: the Stream panel is open on it.
pub fn shown(app: &AppWindow) -> bool {
    app.get_stream_open() && Stream::get(app).get_category() == StreamCategory::Access
}

/// Shows the saved Viewer limit, Password and Streaming rows, and binds Access's own callbacks.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    let send = {
        let proxy = proxy.clone();
        move |event: Event| {
            let _ = proxy.send_event(Msg::Access(event));
        }
    };
    let stream = Stream::get(app);
    let on = send.clone();
    stream.on_link_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(Event::Path(index));
        }
    });
    let on = send.clone();
    stream.on_copy_link(move || on(Event::Copy));
    let on = send.clone();
    stream.on_popover_opened(move || on(Event::Popover));
    let on = send.clone();
    stream.on_viewer_limit_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(Event::ViewerLimit(index));
        }
    });
    let limit = settings.live.viewer_limit;
    let chosen = settings::LIVE_VIEWER_LIMITS.iter().position(|&l| l == limit);
    stream.set_viewer_limit(chosen.map_or(0, |i| i32::try_from(i).unwrap_or(0)));
    let on = send.clone();
    stream.on_password_edited(move |text| on(Event::Password(text.into())));
    stream.set_password(settings.live.password.as_str().into());
    let on = send.clone();
    stream.on_link_settings(move || on(Event::Settings));
    // The settings' Streaming rows: the field checks the address as it is typed.
    let prefs = Prefs::get(app);
    let streaming = &settings.streaming;
    prefs.set_streaming_port(i32::from(streaming.port));
    prefs.set_streaming_upnp(streaming.upnp);
    prefs.set_public_address(streaming.public_address.as_str().into());
    prefs.on_public_address_valid(|text| public_address_valid(&text));
    let on = send.clone();
    prefs.on_streaming_port_changed(move |port| {
        if let Ok(port) = u16::try_from(port).map(|p| p.max(*settings::STREAMING_PORTS.start())) {
            on(Event::Port(port));
        }
    });
    let on = send.clone();
    prefs.on_streaming_upnp_changed(move |upnp| on(Event::Upnp(upnp)));
    prefs.on_public_address_changed(move |text| {
        let text = text.trim().to_owned();
        if public_address_valid(&text) {
            send(Event::PublicAddress(text));
        }
    });
}

/// The **Link** row on the panel; `port` for the card's text.
pub fn show_row(app: &AppWindow, row: &LinkRow, port: u16) {
    let stream = Stream::get(app);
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
    stream.set_link_port(i32::from(port));
}

/// The settings on Streaming with `row` lit until the pointer passes over it or the panel closes
/// (FR-013, FR-033); the panel takes the place of the Stream panel.
pub fn open_streaming_settings(app: &AppWindow, row: StreamingRow) {
    let prefs = Prefs::get(app);
    prefs.set_settings_category(Category::Streaming);
    prefs.set_streaming_flag(row as i32);
    app.set_settings_open(true);
}
