//! The info bubbles' part of the interface: their texts, their display menus, their drag and Pin,
//! and the settings panel's Info bubbles Reset.

use settings::{Arrangement, Settings};
use slint::{ComponentHandle, Global};

use super::logic::arrangement::{kind_at, slint_arrays};
use super::logic::latency;
use super::logic::{Event, Info, Tag};
use crate::core::Proxy;
use crate::ui::{AppWindow, Prefs, Texts};

/// Shows the saved displays and arrangement and binds the bubbles' callbacks (preview extras
/// FR-015, FR-016).
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    let overlay = &settings.overlay;
    app.set_latency_display(latency::latency_index(overlay.latency));
    app.set_fps_display(latency::fps_index(overlay.fps));
    app.set_mode_display(latency::mode_index(overlay.mode));
    show_arrangement(app, &overlay.bubbles);
    let on = proxy.clone();
    app.on_bubble_pin_toggled(move |index| {
        if let Some(kind) = kind_at(index) {
            let _ = on.send_event(Event::PinToggled(kind));
        }
    });
    let on = proxy.clone();
    app.on_bubble_moved(move |kind, corner, index| {
        let (Some(kind), Ok(corner), Ok(index)) = (kind_at(kind), usize::try_from(corner), usize::try_from(index))
        else {
            log::warn!("bubble move to corner {corner} at {index} ignored");
            return;
        };
        let _ = on.send_event(Event::Moved { kind, corner, index });
    });
    let on = proxy.clone();
    app.on_latency_display_changed(move |index| {
        let _ = on.send_event(Event::LatencyPicked(latency::latency_display(index)));
    });
    let on = proxy.clone();
    app.on_fps_display_changed(move |index| {
        let _ = on.send_event(Event::FpsPicked(latency::fps_display(index)));
    });
    let on = proxy.clone();
    app.on_mode_display_changed(move |index| {
        let _ = on.send_event(Event::ModePicked(latency::mode_display(index)));
    });
    let on = proxy.clone();
    app.global::<Prefs>().on_bubbles_reset(move || {
        let _ = on.send_event(Event::Reset);
    });
}

/// The bubbles' texts; all empty hides them.
pub fn show(app: &AppWindow, info: &Info) {
    let (tag, tag_kind) = match &info.tag {
        Some(Tag::Named { name, family }) => (name.as_str().into(), family.as_str().into()),
        Some(Tag::Custom) => (Texts::get(app).get_custom_resolution(), "custom".into()),
        None => (Default::default(), Default::default()),
    };
    app.set_info_source(info.name.as_str().into());
    app.set_info_mode(info.size.as_str().into());
    app.set_info_mode_tag(tag);
    app.set_info_mode_tag_kind(tag_kind);
    app.set_info_mode_aspect(info.aspect.as_str().into());
    app.set_info_fps(info.fps.as_str().into());
    app.set_info_latency(info.latency.as_str().into());
    let parts = info.parts.as_ref();
    let part =
        |part: fn(&latency::LatencyParts) -> &String| parts.map_or_else(Default::default, |p| part(p).as_str().into());
    app.set_info_latency_measured(part(|p| &p.measured));
    app.set_info_latency_estimated(part(|p| &p.estimated));
    app.set_info_latency_total(part(|p| &p.total));
}

/// Hands the bubbles' arrangement to the layout (preview extras research R6), at start and after
/// each change.
pub fn show_arrangement(app: &AppWindow, arrangement: &Arrangement) {
    let arrays = slint_arrays(arrangement);
    app.set_bubble_corner(slint::ModelRc::new(slint::VecModel::from_slice(&arrays.corner)));
    app.set_bubble_rank(slint::ModelRc::new(slint::VecModel::from_slice(&arrays.rank)));
    app.set_bubble_pinned(slint::ModelRc::new(slint::VecModel::from_slice(&arrays.pinned)));
}
