//! The view's part of the interface: the Record and Stream footers' **View in preview** buttons,
//! the toolbar's viewed source and the video area's state message. The buttons reach the view
//! through the panels' callbacks (`Event::Toggle`).

use slint::Global;

use super::logic::{Controls, Message, State};
use crate::features::recording::logic::ShownName;
use crate::ui::{AppWindow, Record, Stream, Texts};

/// Shows the footers' buttons and the toolbar; whether anything changed.
pub fn show_controls(app: &AppWindow, controls: &Controls) -> bool {
    let record = Record::get(app);
    let stream = Stream::get(app);
    let source: slint::SharedString = controls.source.as_str().into();
    let mode: slint::SharedString = controls.mode.as_str().into();
    let changed = (record.get_can_view(), record.get_viewing()) != (controls.recording_can, controls.recording_viewing)
        || (stream.get_can_view(), stream.get_viewing()) != (controls.live_can, controls.live_viewing)
        || app.get_viewed_source() != source
        || app.get_viewed_mode() != mode;
    if !changed {
        return false;
    }
    record.set_can_view(controls.recording_can);
    record.set_viewing(controls.recording_viewing);
    stream.set_can_view(controls.live_can);
    stream.set_viewing(controls.live_viewing);
    app.set_viewed_source(source);
    app.set_viewed_mode(mode);
    true
}

/// Shows the video area's state message in the current language.
pub fn show_state(app: &AppWindow, state: &State) {
    let texts = Texts::get(app);
    let (id, title, detail) = match &state.message {
        Message::Preview { state, name, waiting } => {
            let (id, title, detail) = state_message(state, name, platform::IS_WINDOWS, &texts);
            (if *waiting { "opening" } else { id }, title, detail)
        }
        Message::Viewed { shows, name } => viewed_message(*shows, name, &texts),
    };
    app.set_preview_state(id.into());
    app.set_state_title(title.into());
    let detail = if state.continues {
        texts.get_recording_continues().to_string()
    } else {
        detail
    };
    app.set_state_detail(detail.into());
}

/// A screen's, window's or cast's shown name as the app writes it.
pub fn screen_name(name: &ShownName, texts: &Texts) -> String {
    match name {
        ShownName::Given(text) => text.clone(),
        ShownName::ScreenNumber(n) => texts.invoke_screen_number(i32::try_from(*n).unwrap_or(i32::MAX)).into(),
        ShownName::Screen => texts.get_screen().into(),
        ShownName::Window => texts.get_window().into(),
    }
}

/// What the video area shows for a preview state (data-model.md "Preview state", research R13):
/// the state id of `main.slint`, the title and the detail. `name` is the state's device name;
/// `windows` picks Blocked's texts (the privacy switch on Windows, the device node on Linux).
pub fn state_message(
    state: &crate::features::preview::logic::PreviewState,
    name: &str,
    windows: bool,
    texts: &Texts,
) -> (&'static str, String, String) {
    use crate::features::preview::logic::PreviewState as S;
    let name = slint::SharedString::from(name);
    let (id, title, detail) = match state {
        S::Playing => ("playing", Default::default(), Default::default()),
        S::NoSource => ("no-source", Default::default(), Default::default()),
        // Its title is main.slint's, as the shell's `no-source` (preview extras FR-008).
        S::Hidden => ("hidden", Default::default(), Default::default()),
        S::NoDevices => (
            "no-devices",
            texts.get_preview_no_devices(),
            texts.get_preview_no_devices_detail(),
        ),
        // No text: the video area fades, then shows the progress ring (research R17).
        S::Opening(_) => ("opening", Default::default(), Default::default()),
        S::Disconnected(_) => (
            "disconnected",
            texts.invoke_preview_disconnected(name),
            texts.get_preview_disconnected_detail(),
        ),
        S::Blocked { .. } if windows => (
            "blocked",
            texts.get_preview_blocked(),
            texts.get_preview_blocked_detail(),
        ),
        // Linux: the node that could not be opened, else the device's name.
        S::Blocked { node, .. } => (
            "blocked",
            texts.invoke_preview_cannot_open(node.as_deref().map_or(name, Into::into)),
            texts.get_preview_no_permission(),
        ),
        S::InUse(_) => (
            "in-use",
            texts.get_preview_in_use(),
            texts.invoke_preview_in_use_detail(name),
        ),
        S::NoSignal(_) => (
            "no-signal",
            texts.get_preview_no_signal(),
            texts.get_preview_no_signal_detail(),
        ),
        // The same while a try opens the device.
        S::Reconnecting(_) => ("reconnecting", texts.get_reconnecting(), name),
        S::Failed(_) => ("failed", texts.invoke_preview_cannot_open(name), Default::default()),
    };
    (id, title.into(), detail.into())
}

/// The video area while **View in preview** shows the recording's source (recording FR-015): its
/// frames (`playing`), "Window minimized" (FR-013) or the source's disconnected state (FR-013a),
/// both with "Recording continues" and no action.
pub fn viewed_message(shows: super::logic::Shows, name: &str, texts: &Texts) -> (&'static str, String, String) {
    use super::logic::Shows;
    match shows {
        Shows::Video => ("playing", String::new(), String::new()),
        Shows::Minimized => (
            "window-minimized",
            texts.get_window_minimized().into(),
            texts.get_recording_continues().into(),
        ),
        Shows::Missing => (
            "viewed-disconnected",
            texts.invoke_preview_disconnected(name.into()).into(),
            texts.get_recording_continues().into(),
        ),
    }
}
