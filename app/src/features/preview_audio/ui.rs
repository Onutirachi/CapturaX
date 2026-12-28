//! The preview audio's part of the interface: the volume button with its slider and wheel, the
//! Audio select, and the settings panel's Audio category with its Exclusive boxes.

use settings::Settings;
use slint::Global;

use super::logic::{Event, Menus, icon_name};
use crate::core::Proxy;
use crate::ui::{AppWindow, AudioEndpointRow, MenuItem, Prefs, Texts};

/// Shows the saved volume (the session's bridge reads it when it opens) and binds the volume
/// button, the Audio select and the Exclusive boxes (FR-008, FR-009, FR-011, FR-014).
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    let audio = &settings.audio;
    app.set_volume(i32::from(audio.volume));
    app.set_muted(audio.muted);
    app.set_volume_icon(icon_name(audio.volume, audio.muted).into());
    let on = proxy.clone();
    app.on_volume_changed(move |level, muted| {
        let _ = on.send_event(Event::Volume {
            level: level.clamp(0, 100) as u8,
            muted,
        });
    });
    let on = proxy.clone();
    app.on_volume_wheel(move |delta| {
        let _ = on.send_event(Event::Wheel(delta));
    });
    let on = proxy.clone();
    app.on_audio_picked(move |index| {
        let _ = on.send_event(Event::Picked(index));
    });
    let prefs = Prefs::get(app);
    // Exclusive mode is Windows only (FR-014, FR-016).
    prefs.set_exclusive_available(platform::IS_WINDOWS);
    let on = proxy.clone();
    prefs.on_exclusive_changed(move |id, v| {
        let _ = on.send_event(Event::Exclusive { id: id.into(), on: v });
    });
}

/// The wheel moved the volume: the button shows the level, unmuted.
pub fn show_volume(app: &AppWindow, level: u8) {
    app.set_volume(i32::from(level));
    app.set_muted(false);
}

/// The Audio select's menu, value and tag, and the settings panel's Audio category. The select's
/// row is the input in use: none without a video device, so its value stays empty then.
pub fn show(app: &AppWindow, menus: &Menus) {
    let texts = Texts::get(app);
    let model = |items: &[super::logic::Item]| {
        let rows: Vec<MenuItem> = audio_items(items, &texts);
        slint::ModelRc::new(slint::VecModel::from(rows))
    };
    let current = menus
        .menu
        .iter()
        .position(|i| i.current && matches!(i.pick, Some(super::logic::Pick::Input(_))))
        .map_or(-1, |i| i32::try_from(i).unwrap_or(-1));
    app.set_audio_current(current);
    app.set_audio_items(model(&menus.menu));
    app.set_audio_value(
        menus
            .value
            .as_ref()
            .map_or_else(Default::default, |label| audio_label(label, &texts)),
    );
    app.set_audio_off(menus.value == Some(super::logic::Label::NoAudio));
    let (tag, tag_kind) = audio_tag(menus.tag, &texts);
    app.set_audio_tag(tag);
    app.set_audio_tag_kind(tag_kind.into());
    let prefs = Prefs::get(app);
    crate::ui::sync_rows(&prefs.get_audio_inputs(), endpoint_rows(&menus.endpoints.0), |m| {
        prefs.set_audio_inputs(m);
    });
    crate::ui::sync_rows(&prefs.get_audio_outputs(), endpoint_rows(&menus.endpoints.1), |m| {
        prefs.set_audio_outputs(m);
    });
}

/// The rows of the Audio menu as Slint shows them; the choices in use are checked (the menu marks
/// an input and an output). The state's notice is a `state` row (its title, the device's name, its
/// detail), its action an `action` row drawn inside the notice's card; both carry the notice's
/// tone (FR-017).
fn audio_items(items: &[super::logic::Item], texts: &Texts) -> Vec<MenuItem> {
    use super::logic::Label;
    let mut tone = "";
    items
        .iter()
        .map(|item| {
            let (kind, name, detail) = match &item.text {
                Label::Notice(notice) => {
                    tone = audio_notice_tone(notice);
                    (
                        "state",
                        audio_notice_name(notice, texts),
                        audio_notice_detail(notice, texts),
                    )
                }
                Label::Action(_) => ("action", Default::default(), Default::default()),
                label if label.is_header() => ("header", Default::default(), Default::default()),
                _ if item.missing => ("", Default::default(), texts.get_audio_tag_disconnected()),
                _ => ("", Default::default(), Default::default()),
            };
            MenuItem {
                text: audio_label(&item.text, texts),
                kind: kind.into(),
                name,
                detail,
                tone: if kind == "state" || kind == "action" { tone } else { "" }.into(),
                checked: item.current,
                tag: if item.exclusive {
                    texts.get_audio_tag_exclusive()
                } else {
                    Default::default()
                },
                tag_kind: if item.exclusive { "accent" } else { "" }.into(),
                ..Default::default()
            }
        })
        .collect()
}

/// The tone of the Audio menu's notice card: the tag's (`warn`, `bad`), none for No paired audio.
fn audio_notice_tone(notice: &super::logic::Notice) -> &'static str {
    use super::logic::Notice;
    match notice {
        Notice::NoPair => "",
        Notice::Disconnected(_)
        | Notice::Reconnecting(_)
        | Notice::InUse(_)
        | Notice::Held(_)
        | Notice::Fallback(_)
        | Notice::Unavailable
        | Notice::NoSound => "warn",
        Notice::Blocked | Notice::Failed(_) => "bad",
    }
}

/// The device line of the Audio menu's notice (FR-022): the device at fault, none when no one
/// device is.
fn audio_notice_name(notice: &super::logic::Notice, texts: &Texts) -> slint::SharedString {
    use super::logic::Notice;
    match notice {
        Notice::NoPair | Notice::Blocked | Notice::Unavailable | Notice::NoSound => Default::default(),
        Notice::Failed(name) | Notice::Reconnecting(name) if name.is_empty() => {
            texts.get_audio_system_default_unnamed()
        }
        Notice::Disconnected(name)
        | Notice::Reconnecting(name)
        | Notice::InUse(name)
        | Notice::Held(name)
        | Notice::Failed(name)
        | Notice::Fallback(name) => name.as_str().into(),
    }
}

/// The detail line of the Audio menu's notice (FR-022); the actions are rows of their own.
fn audio_notice_detail(notice: &super::logic::Notice, texts: &Texts) -> slint::SharedString {
    use super::logic::Notice;
    match notice {
        Notice::NoPair => texts.get_audio_choose_input(),
        Notice::Disconnected(_) => texts.get_preview_disconnected_detail(),
        Notice::Blocked => texts.get_preview_blocked_detail(),
        Notice::InUse(_) => texts.get_audio_exclusive_unavailable(),
        Notice::Reconnecting(_) | Notice::Held(_) | Notice::Failed(_) => Default::default(),
        Notice::Fallback(_) => texts.get_audio_using_default(),
        Notice::Unavailable => texts.get_audio_unavailable_detail(),
        Notice::NoSound => texts.get_audio_no_sound_detail(),
    }
}

/// The tag before the Audio select's value and its kind (tag.slint): `warn` or `bad` for a
/// state, `rate` (outlined) for Exclusive, which is no problem.
fn audio_tag(tag: Option<super::logic::StateTag>, texts: &Texts) -> (slint::SharedString, &'static str) {
    use super::logic::StateTag;
    match tag {
        None => (Default::default(), ""),
        Some(StateTag::Disconnected) => (texts.get_audio_tag_disconnected(), "warn"),
        Some(StateTag::Reconnecting) => (texts.get_reconnecting(), "warn"),
        Some(StateTag::InUse) => (texts.get_preview_in_use(), "warn"),
        Some(StateTag::Blocked) => (texts.get_audio_tag_blocked(), "bad"),
        Some(StateTag::Failed) => (texts.get_audio_tag_failed(), "bad"),
        Some(StateTag::Unavailable) => (texts.get_audio_tag_unavailable(), "warn"),
    }
}

/// The rows of the settings panel's Audio category (preview audio FR-014).
fn endpoint_rows(rows: &[super::logic::ExclusiveRow]) -> Vec<AudioEndpointRow> {
    rows.iter()
        .map(|row| AudioEndpointRow {
            id: row.id.as_str().into(),
            name: row.name.as_str().into(),
            exclusive: row.exclusive,
            in_use: row.in_use,
        })
        .collect()
}

/// The text of an Audio menu label (also the Audio select's value) from the catalog.
fn audio_label(label: &super::logic::Label, texts: &Texts) -> slint::SharedString {
    use super::logic::{Action, Label};
    match label {
        Label::Inputs => texts.get_audio_inputs(),
        Label::Outputs => texts.get_audio_outputs(),
        Label::Auto(Some(name)) => texts.invoke_audio_auto(name.as_str().into()),
        Label::Auto(None) => texts.get_audio_auto_none(),
        Label::NoAudio => texts.get_audio_no_audio(),
        Label::SystemDefault(Some(name)) => texts.invoke_audio_system_default(name.as_str().into()),
        Label::SystemDefault(None) => texts.get_audio_system_default_unnamed(),
        Label::Plain(text) => text.as_str().into(),
        Label::Notice(notice) => {
            use super::logic::Notice;
            match notice {
                Notice::NoPair => texts.get_audio_no_pair(),
                Notice::Disconnected(_) | Notice::Fallback(_) => texts.get_audio_device_disconnected(),
                Notice::Reconnecting(_) => texts.get_reconnecting(),
                Notice::Blocked => texts.get_preview_blocked(),
                Notice::InUse(_) | Notice::Held(_) => texts.get_audio_device_in_use(),
                Notice::Failed(_) => texts.get_audio_cannot_open(),
                Notice::Unavailable | Notice::NoSound => texts.get_audio_unavailable(),
            }
        }
        Label::Action(Action::TryAgain) => texts.get_try_again(),
        Label::Action(Action::OpenPrivacy) => texts.get_open_privacy(),
    }
}
