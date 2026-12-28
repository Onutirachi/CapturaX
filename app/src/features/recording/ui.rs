//! The recording's interface: the Record panel (recording FR-002 to FR-026) and the recording
//! bubble's display menu (FR-034). Each callback only turns the action into an event (code
//! structure FR-009). **View in preview** goes to the view, the source tabs' clicks to the source tabs.

use settings::Settings;
use slint::Global as _;

use super::logic::{Event, StopFrom, bubble_display, bubble_index};
use crate::core::{Msg, Proxy};
use crate::features::source_tabs::ui::{self as tabs, TabsUi};
use crate::panels::quality::QualityUi;
use crate::ui::{AppWindow, Record, RecordCategory};

/// Shows the saved choices and binds the panel's and the bubble's callbacks.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    app.set_recording_display(bubble_index(settings.overlay.recording));
    let on = proxy.clone();
    app.on_recording_display_changed(move |index| {
        let _ = on.send_event(Event::Display(bubble_display(index)));
    });
    let record = Record::get(app);
    // The last category used (FR-002).
    record.set_category(match settings.recording.category {
        settings::RecordCategory::Source => RecordCategory::Source,
        settings::RecordCategory::Audio => RecordCategory::Audio,
        settings::RecordCategory::Quality => RecordCategory::Quality,
    });
    let send = {
        let proxy = proxy.clone();
        move |msg: Msg| {
            let _ = proxy.send_event(msg);
        }
    };
    let on = send.clone();
    record.on_category_changed(move |category| {
        let category = match category {
            RecordCategory::Source => settings::RecordCategory::Source,
            RecordCategory::Audio => settings::RecordCategory::Audio,
            RecordCategory::Quality => settings::RecordCategory::Quality,
        };
        on(Event::Category(category).into());
    });
    let on = send.clone();
    record.on_start(move || on(Event::StartAsked.into()));
    let on = send.clone();
    record.on_device_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(Event::Device(index).into());
        }
    });
    let on = send.clone();
    record.on_stop(move || on(Event::Stop(StopFrom::Button).into()));
    let on = send.clone();
    record.on_view(move || {
        on(Msg::View(crate::features::view::Event::Toggle(
            crate::services::screens::Consumer::Recording,
        )))
    });
    let on = send.clone();
    record.on_view_changed(move || on(tabs::msg(TabsUi::ViewChanged)));
    // Quality's callbacks only the Record panel has: Mode, Color range, Color standard and
    // Codec.
    let index = |i: i32| usize::try_from(i).ok();
    let quality = |ui: QualityUi| Msg::from(Event::Quality(ui));
    let on = send.clone();
    record.on_quality_mode_picked(move |i| index(i).into_iter().for_each(|i| on(quality(QualityUi::Mode(i)))));
    let on = send.clone();
    record.on_quality_range_picked(move |i| index(i).into_iter().for_each(|i| on(quality(QualityUi::Range(i)))));
    let on = send.clone();
    record.on_quality_standard_picked(move |i| index(i).into_iter().for_each(|i| on(quality(QualityUi::Standard(i)))));
    let on = send.clone();
    record.on_quality_codec_picked(move |i| index(i).into_iter().for_each(|i| on(quality(QualityUi::Codec(i)))));
    crate::panels::ui::bind_shared!(
        Record,
        app,
        send,
        audio: |ui| Msg::from(Event::Audio(ui)),
        quality: quality,
        tabs: tabs::msg,
    );
}
