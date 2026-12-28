//! The preview's part of the interface: the toolbar's Device, Mode and Color range selects, the
//! state message's **Try again** and the dock's preview button.

use capture::{ColorChoice, Range, RangeChoice, StandardChoice};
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
    app.on_color_standard_changed(move |index| {
        let _ = on.send_event(Event::StandardPicked(index));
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

/// The colors of the toolbar's device: the choices, and the range in use when known.
pub fn show_color(app: &AppWindow, choice: ColorChoice, in_use: Option<Range>) {
    app.set_color_range(match choice.range {
        RangeChoice::Auto => 0,
        RangeChoice::Full => 1,
        RangeChoice::Limited => 2,
    });
    app.set_color_standard(standard_index(choice.standard));
    app.set_range_full(in_use == Some(Range::Full));
    app.set_range_known(in_use.is_some());
}

/// The index of a color standard in the toolbar's group and the Record panel's row.
pub fn standard_index(standard: StandardChoice) -> i32 {
    match standard {
        StandardChoice::Auto => 0,
        StandardChoice::Bt601 => 1,
        StandardChoice::Bt709 => 2,
    }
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
        let rows: Vec<MenuItem> = items.iter().map(|i| menu_item(i, &texts)).collect();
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

/// A row of the device or mode menu as Slint shows it, its named texts read from the catalog.
pub fn menu_item(item: &Item, texts: &Texts) -> MenuItem {
    use super::logic::Label;
    let text = match &item.text {
        Label::Plain(text) => text.as_str().into(),
        Label::NoDevices => texts.get_preview_no_devices(),
        Label::Automatic => texts.get_modes_automatic(),
        Label::Modes => texts.get_modes_native(),
        Label::Auto(choice) => auto_name(choice, texts),
    };
    let detail = item
        .detail
        .as_ref()
        .map_or_else(Default::default, |d| match &d.automatic {
            Some(choice) => texts.invoke_mode_auto_detail(auto_name(choice, texts), d.mode.as_str().into()),
            None => d.mode.as_str().into(),
        });
    let (tag, tag_kind, aspect) = item.tags.map_or_else(Default::default, |t| {
        let aspect = t.aspect.to_string().into();
        match t.name {
            Some(name) => (
                name.into(),
                t.family.map_or_else(|| "custom".into(), |f| f.to_string().into()),
                aspect,
            ),
            None => (texts.get_custom_resolution(), "custom".into(), aspect),
        }
    });
    MenuItem {
        text,
        kind: if item.text.is_header() {
            "header".into()
        } else {
            Default::default()
        },
        detail,
        rate: item
            .rate
            .as_ref()
            .map_or_else(Default::default, |r| texts.invoke_rate(r.as_str().into())),
        tag,
        tag_kind,
        aspect,
        disabled: item.disabled,
        ..Default::default()
    }
}

/// The name of an automatic mode choice; a manual one has none.
fn auto_name(choice: &capture::mode::ModeChoice, texts: &Texts) -> slint::SharedString {
    use capture::mode::ModeChoice as C;
    match choice {
        C::AutoSource => texts.get_mode_auto_source(),
        C::AutoMaxResolution => texts.get_mode_auto_max_resolution(),
        C::AutoMaxFps => texts.get_mode_auto_max_fps(),
        C::Manual { .. } => Default::default(),
    }
}
