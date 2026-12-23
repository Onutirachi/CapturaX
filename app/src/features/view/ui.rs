//! The view's part of the interface: the Record and Stream footers' **View in preview** buttons,
//! the toolbar's viewed source and the video area's state message. The buttons themselves reach
//! `App` through the panels' callbacks until the recording and the live move (plan steps 9, 10).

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
            let (id, title, detail) = crate::ui::state_message(state, name, platform::IS_WINDOWS, &texts);
            (if *waiting { "opening" } else { id }, title, detail)
        }
        Message::Viewed { shows, name } => crate::ui::viewed_message(*shows, name, &texts),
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
