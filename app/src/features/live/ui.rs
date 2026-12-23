//! The live's interface: the Stream panel (direct link FR-003 to FR-018) and the live bubble's
//! display menu (FR-038). Each callback only turns the action into an event (code structure
//! FR-009). **View in preview** goes to the view, the source tabs to their feature; the panel's
//! opening and its categories tell Access too, which binds its own rows.

use settings::Settings;
use slint::Global as _;

use super::logic::{Event, GoFrom, StopFrom, bubble_display, bubble_index};
use crate::app::UserEvent;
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
    let access = || Msg::Access(crate::features::access::Event::Shown);
    let on = send.clone();
    stream.on_category_changed(move |category| {
        let category = match category {
            StreamCategory::Source => settings::LiveCategory::Source,
            StreamCategory::Audio => settings::LiveCategory::Audio,
            StreamCategory::Quality => settings::LiveCategory::Quality,
            StreamCategory::Access => settings::LiveCategory::Access,
        };
        on(Event::Category(category).into());
        on(access());
    });
    let on = send.clone();
    stream.on_go_live(move |popover| {
        let from = if popover { GoFrom::Popover } else { GoFrom::Panel };
        on(Event::GoAsked(from).into());
    });
    let on = send.clone();
    stream.on_stop(move |popover| {
        let from = if popover { StopFrom::Popover } else { StopFrom::Button };
        on(Event::Stop(from).into());
    });
    let on = send.clone();
    stream.on_apply(move || on(Event::ApplyAsked.into()));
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
    // Access shows or hides (direct link T035); the panel opening or closing also starts or stops
    // the Source category's cards (T047).
    let cards = |ui: TabsUi| Msg::from(UserEvent::SourceTabs(ui));
    let on = send.clone();
    stream.on_view_changed(move || {
        on(access());
        on(cards(TabsUi::ViewChanged));
    });
    let on = send.clone();
    stream.on_source_view_changed(move || on(cards(TabsUi::ViewChanged)));
    crate::panels::ui::bind_shared!(
        Stream,
        app,
        send,
        audio: |ui| Msg::from(Event::Audio(ui)),
        quality: |ui| Msg::from(Event::Quality(ui)),
        tabs: cards,
    );
}
