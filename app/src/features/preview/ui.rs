//! The preview's part of the interface: the toolbar's Device, Mode and Color range selects, the
//! state message's **Try again** and the dock's preview button.

use capture::{Range, RangeChoice};
use slint::Global;

use super::logic::{Event, Item, Lock, Menus, PreviewButton, PreviewIcon, Toolbar};
use crate::core::Proxy;
use crate::ui::{AppWindow, MenuItem, Texts};

/// Binds the toolbar's selects, **Try again** and the preview button.
pub fn bind(app: &AppWindow, proxy: &Proxy) {
    let on = proxy.clone();
    app.on_color_range_changed(move |index| {
        let _ = on.send_event(Event::RangePicked(index));
    });
    let on = proxy.clone();
    app.on_device_picked(move |index| {
        let _ = on.send_event(Event::DevicePicked(index));
    });
    let on = proxy.clone();
    app.on_mode_picked(move |index| {
        let _ = on.send_event(Event::ModePicked(index));
    });
    let on = proxy.clone();
    app.on_try_again(move || {
        let _ = on.send_event(Event::TryAgain);
    });
    let on = proxy.clone();
    app.on_preview_toggled(move || {
        let _ = on.send_event(Event::Toggled);
    });
}

/// The color range of the toolbar's device: the choice, and the range in use when known.
pub fn show_range(app: &AppWindow, choice: RangeChoice, in_use: Option<Range>) {
    app.set_color_range(match choice {
        RangeChoice::Auto => 0,
        RangeChoice::Full => 1,
        RangeChoice::Limited => 2,
    });
    app.set_range_full(in_use == Some(Range::Full));
    app.set_range_known(in_use.is_some());
}

pub fn show_button(app: &AppWindow, button: PreviewButton) {
    app.set_preview_hidden(button.icon == PreviewIcon::Hidden);
    app.set_preview_enabled(button.enabled);
}

/// The toolbar besides its menus; true when the locks changed (recording FR-024, direct link
/// FR-008), which asks for a new frame.
pub fn show_toolbar(app: &AppWindow, toolbar: &Toolbar) -> bool {
    app.set_modes_reachable(toolbar.modes_reachable);
    app.set_device_open(toolbar.device_open);
    app.set_device_missing(toolbar.device_missing.as_str().into());
    let (locked, by_live) = (toolbar.lock.is_some(), toolbar.lock == Some(Lock::Live));
    if app.get_choices_locked() == locked && app.get_choices_locked_by_live() == by_live {
        return false;
    }
    app.set_choices_locked(locked);
    app.set_choices_locked_by_live(by_live);
    true
}

/// The device and mode menus, each with its current row.
pub fn show_menus(app: &AppWindow, (devices, modes): &Menus) {
    let texts = Texts::get(app);
    let model = |items: &[Item]| {
        let rows: Vec<MenuItem> = items.iter().map(|i| crate::ui::menu_item(i, &texts)).collect();
        slint::ModelRc::new(slint::VecModel::from(rows))
    };
    let current = |items: &[Item]| {
        items
            .iter()
            .position(|i| i.current)
            .map_or(-1, |i| i32::try_from(i).unwrap_or(-1))
    };
    app.set_device(current(devices));
    app.set_mode(current(modes));
    app.set_devices(model(devices));
    app.set_modes(model(modes));
}
