//! The live's interface: the Stream panel (direct link FR-003 to FR-018) and the live bubble's
//! display menu (FR-038). Each callback only turns the action into an event (code structure
//! FR-009). **View in preview** goes to the view; Go live and Apply still go to `App` until the
//! pending changes leave it, Access until it moves (T039), and the source tabs to their feature.

use settings::Settings;
use slint::Global as _;

use super::logic::{Event, GoFrom, StopFrom, bubble_display, bubble_index};
use crate::app::UserEvent;
use crate::app::access::AccessUi;
use crate::app::streamer::StreamUi;
use crate::core::{Msg, Proxy};
use crate::features::source_tabs::ui::TabsUi;
use crate::ui::{AppWindow, Stream, StreamCategory};

/// Shows the saved choices and binds the panel's and the bubble's callbacks. Opening the panel
/// opens no device or capture.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    app.set_live_display(bubble_index(settings.overlay.live));
    let on = proxy.clone();
    app.on_live_display_changed(move |index| {
        let _ = on.send_event(Msg::Live(Event::Display(bubble_display(index))));
    });
    let stream = Stream::get(app);
    // The last category used, Source the first time (FR-003).
    stream.set_category(match settings.live.category {
        settings::LiveCategory::Source => StreamCategory::Source,
        settings::LiveCategory::Audio => StreamCategory::Audio,
        settings::LiveCategory::Quality => StreamCategory::Quality,
        settings::LiveCategory::Access => StreamCategory::Access,
    });
    let send = {
        let proxy = proxy.clone();
        move |msg: Msg| {
            let _ = proxy.send_event(msg);
        }
    };
    let access = |ui: AccessUi| Msg::from(UserEvent::StreamUi(StreamUi::Access(ui)));
    let on = send.clone();
    stream.on_category_changed(move |category| {
        let category = match category {
            StreamCategory::Source => settings::LiveCategory::Source,
            StreamCategory::Audio => settings::LiveCategory::Audio,
            StreamCategory::Quality => settings::LiveCategory::Quality,
            StreamCategory::Access => settings::LiveCategory::Access,
        };
        on(Event::Category(category).into());
        on(access(AccessUi::Shown));
    });
    let on = send.clone();
    stream.on_go_live(move |popover| {
        let from = if popover { GoFrom::Popover } else { GoFrom::Panel };
        on(UserEvent::StreamUi(StreamUi::GoLive(from)).into());
    });
    let on = send.clone();
    stream.on_stop(move |popover| {
        let from = if popover { StopFrom::Popover } else { StopFrom::Button };
        on(Event::Stop(from).into());
    });
    let on = send.clone();
    stream.on_apply(move || on(UserEvent::StreamUi(StreamUi::Apply).into()));
    let on = send.clone();
    stream.on_view(move || {
        on(Msg::View(crate::features::view::Event::Toggle(
            crate::services::screens::Consumer::Live,
        )))
    });
    let on = send.clone();
    stream.on_device_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(Event::Device(index).into());
        }
    });
    // Access (direct link T035): shown or hidden, a path picked, Copy and the card's button. The
    // panel opening or closing also starts or stops the Source category's cards (T047).
    let cards = |ui: TabsUi| Msg::from(UserEvent::SourceTabs(ui));
    let on = send.clone();
    stream.on_view_changed(move || {
        on(access(AccessUi::Shown));
        on(cards(TabsUi::ViewChanged));
    });
    let on = send.clone();
    stream.on_source_view_changed(move || on(cards(TabsUi::ViewChanged)));
    let on = send.clone();
    stream.on_link_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(access(AccessUi::Path(index)));
        }
    });
    let on = send.clone();
    stream.on_copy_link(move || on(access(AccessUi::Copy)));
    let on = send.clone();
    stream.on_popover_opened(move || on(access(AccessUi::Popover)));
    let on = send.clone();
    stream.on_viewer_limit_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(access(AccessUi::ViewerLimit(index)));
        }
    });
    let limit = settings.live.viewer_limit;
    let chosen = settings::LIVE_VIEWER_LIMITS.iter().position(|&l| l == limit);
    stream.set_viewer_limit(chosen.map_or(0, |i| i32::try_from(i).unwrap_or(0)));
    let on = send.clone();
    stream.on_password_edited(move |text| on(access(AccessUi::Password(text.into()))));
    stream.set_password(settings.live.password.as_str().into());
    let on = send.clone();
    stream.on_link_settings(move || on(access(AccessUi::Settings)));
    crate::panels::ui::bind_shared!(
        Stream,
        app,
        send,
        audio: |ui| Msg::from(Event::Audio(ui)),
        quality: |ui| Msg::from(Event::Quality(ui)),
        tabs: cards,
    );
}
