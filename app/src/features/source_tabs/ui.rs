//! The source tabs' part of the interface: what the panels' Source categories show, the tabs'
//! starting state, the cards and the Linux card. The tabs' clicks come through the panels' callbacks
//! ([`TabsUi`]), each turned into its feature's event ([`msg`]).

use std::collections::HashMap;

use platform::capture::{Rgba, Thumbnail};
use platform::screencast::ScreenCast;
use slint::{ComponentHandle, Global};

use super::logic::{Cards, CastCard, PanelCards, View};
use crate::core::Msg;
use crate::features::recording::logic::ShownName;
use crate::panels::Panel;
use crate::panels::cards::{self, ScreenCard, SourceTab, WindowCard};
use crate::ui::{AppWindow, Record, RecordCard, RecordCast, RecordCategory, Stream, StreamCategory};

/// The card's measures (elements/source-card.slint), logical pixels: the app icon on the name line and in
/// a minimized window's image box, the image box's corner radius.
pub const NAME_ICON: f32 = 18.0;
pub const MINIMIZED_ICON: f32 = 40.0;
pub const IMAGE_RADIUS: f32 = 8.0;
/// The Linux card's image box width, logical pixels (elements/source-card.slint
/// `SourceCards.wide-image`).
pub const CAST_IMAGE: f32 = 220.0;

/// What the panels' source tabs ask (indexes into the cards last shown).
#[derive(Debug, Clone, Copy)]
pub enum TabsUi {
    /// A panel opened or closed, or another category or tab shows.
    ViewChanged,
    Screen(Panel, usize),
    Window(Panel, usize),
    TitleBar(Panel, bool),
    /// Linux: **Choose** or **Change**.
    Choose(Panel),
    /// Linux: a click on the card.
    CastPicked(Panel),
}

/// The event a source tab's click is: the source tabs' own, the Title bar switch the recording's or
/// the live's.
pub fn msg(ui: TabsUi) -> Msg {
    use super::logic::Event;
    match ui {
        TabsUi::ViewChanged => Event::ViewChanged.into(),
        TabsUi::Screen(panel, index) => Event::PickScreen(panel, index).into(),
        TabsUi::Window(panel, index) => Event::PickWindow(panel, index).into(),
        TabsUi::Choose(panel) => Event::Choose(panel).into(),
        TabsUi::CastPicked(panel) => Event::CastPicked(panel).into(),
        TabsUi::TitleBar(Panel::Record, on) => crate::features::recording::Event::TitleBar(on).into(),
        TabsUi::TitleBar(Panel::Stream, on) => crate::features::live::Event::TitleBar(on).into(),
    }
}

/// A window's app icon: the pixels it was made from, then the name line's and the minimized
/// image's sizes.
pub type Icon = (Rgba, slint::Image, slint::Image);

/// The panel on its Source category's Screen or window tab, opened (Linux, Start or Go live with
/// the portal's source and nothing to restore; recording FR-035, direct link FR-032). Whether the
/// window is to show: the Record panel when it opened, the Stream panel always.
pub fn show_cast_tab(app: &AppWindow, panel: Panel) -> bool {
    match panel {
        Panel::Record => {
            let record = Record::get(app);
            record.set_category(RecordCategory::Source);
            record.set_source_tab(cards::CAST_TAB);
            let opens = !app.get_record_open();
            app.set_record_open(true);
            opens
        }
        Panel::Stream => {
            let stream = Stream::get(app);
            stream.set_category(StreamCategory::Source);
            stream.set_source_tab(cards::CAST_TAB);
            app.set_stream_open(true);
            true
        }
    }
}

/// What the panels' Source categories show now.
pub fn view(app: &AppWindow) -> View {
    View {
        cards: shown_card_tab(app),
        record_cast: cast_tab_shown(app, Panel::Record),
        stream_cast: cast_tab_shown(app, Panel::Stream),
        record_open: app.get_record_open(),
        stream_open: app.get_stream_open(),
    }
}

/// The card tab that shows now: the Record panel's or the Stream panel's, open on Source with
/// Screens or Windows chosen. Only one panel is open at a time, so at most one card tab shows.
fn shown_card_tab(app: &AppWindow) -> Option<(Panel, SourceTab)> {
    let record = Record::get(app);
    if record.get_card_tabs()
        && let Some(tab) = cards::shown_tab(
            app.get_record_open(),
            record.get_category() == RecordCategory::Source,
            SourceTab::at(record.get_source_tab()),
        )
    {
        return Some((Panel::Record, tab));
    }
    let stream = Stream::get(app);
    if stream.get_card_tabs()
        && let Some(tab) = cards::shown_tab(
            app.get_stream_open(),
            stream.get_category() == StreamCategory::Source,
            SourceTab::at(stream.get_source_tab()),
        )
    {
        return Some((Panel::Stream, tab));
    }
    None
}

/// Whether the panel's Screen or window tab shows: the panel open on Source, on Screen or window,
/// the desktop with a picker.
fn cast_tab_shown(app: &AppWindow, panel: Panel) -> bool {
    match panel {
        Panel::Record => {
            let record = Record::get(app);
            record.get_cast_tab()
                && record.get_cast_available()
                && app.get_record_open()
                && record.get_category() == RecordCategory::Source
                && record.get_source_tab() == cards::CAST_TAB
        }
        Panel::Stream => {
            let stream = Stream::get(app);
            stream.get_cast_tab()
                && stream.get_cast_available()
                && app.get_stream_open()
                && stream.get_category() == StreamCategory::Source
                && stream.get_source_tab() == cards::CAST_TAB
        }
    }
}

/// Sets the tabs' starting state in both panels (recording FR-006, FR-010, FR-011a, FR-014; direct
/// link FR-007): whether the card tabs (Windows) or the Screen or window tab (Linux) exist, whether
/// the desktop has a picker, the tab each panel opens on, the Title bar switches.
pub fn init(record: &Record<'_>, stream: &Stream<'_>, settings: &settings::Settings) {
    let card_tabs = platform::IS_WINDOWS;
    record.set_card_tabs(card_tabs);
    record.set_title_bar(settings.recording.title_bar);
    stream.set_card_tabs(card_tabs);
    stream.set_title_bar(settings.live.title_bar);
    if card_tabs {
        let screens = platform::capture::screens();
        record.set_source_tab(cards::initial_tab(&settings.recording, &screens).index());
        stream.set_source_tab(cards::initial_tab(&settings.live, &screens).index());
    }
    let cast_tab = !platform::IS_WINDOWS;
    record.set_cast_tab(cast_tab);
    stream.set_cast_tab(cast_tab);
    if cast_tab {
        let available = ScreenCast::available();
        record.set_cast_available(available);
        stream.set_cast_available(available);
        record.set_source_tab(cards::initial_cast_tab(&settings.recording, available));
        stream.set_source_tab(cards::initial_cast_tab(&settings.live, available));
    }
}

/// The window's scale factor.
pub fn scale(app: &AppWindow) -> f32 {
    app.window().scale_factor()
}

/// The panel's card image box width, logical pixels (both panels are as wide).
pub fn card_image_width(app: &AppWindow, panel: Panel) -> f32 {
    match panel {
        Panel::Stream => Stream::get(app).get_card_image_width(),
        Panel::Record => Record::get(app).get_card_image_width(),
    }
}

/// Shows the cards of both tabs in both panels (FR-008), with the images and icons kept.
pub fn show_cards(
    app: &AppWindow,
    cards: &Cards,
    images: &HashMap<Thumbnail, slint::Image>,
    icons: &HashMap<u64, Icon>,
) {
    let model = |cards: &PanelCards| {
        let screens: Vec<RecordCard> = cards.screens.iter().map(|card| screen_card(card, images)).collect();
        let windows: Vec<RecordCard> = cards
            .windows
            .iter()
            .map(|card| window_card(card, images, icons))
            .collect();
        (screens, windows)
    };
    let record = Record::get(app);
    let (screens, windows) = model(&cards.record);
    crate::ui::sync_rows(&record.get_screens(), screens, |m| record.set_screens(m));
    crate::ui::sync_rows(&record.get_windows(), windows, |m| record.set_windows(m));
    let stream = Stream::get(app);
    let (screens, windows) = model(&cards.stream);
    crate::ui::sync_rows(&stream.get_screens(), screens, |m| stream.set_screens(m));
    crate::ui::sync_rows(&stream.get_windows(), windows, |m| stream.set_windows(m));
}

fn screen_card(card: &ScreenCard, images: &HashMap<Thumbnail, slint::Image>) -> RecordCard {
    let (name, number) = shown_name(&card.name);
    let aspect = capture::tags::aspect(card.width, card.height);
    RecordCard {
        image: images
            .get(&Thumbnail::Screen(card.path.clone()))
            .cloned()
            .unwrap_or_default(),
        icon: slint::Image::default(),
        large_icon: slint::Image::default(),
        name,
        number,
        size: size(card.width, card.height),
        rate: if card.refresh_hz > 0 {
            card.refresh_hz.to_string().into()
        } else {
            Default::default()
        },
        aspect: aspect.to_string().into(),
        minimized: false,
        chosen: card.chosen,
    }
}

fn window_card(card: &WindowCard, images: &HashMap<Thumbnail, slint::Image>, icons: &HashMap<u64, Icon>) -> RecordCard {
    let (name, number) = shown_name(&card.name);
    RecordCard {
        image: if card.minimized {
            slint::Image::default()
        } else {
            images.get(&Thumbnail::Window(card.handle)).cloned().unwrap_or_default()
        },
        icon: icons
            .get(&card.handle)
            .map(|(_, small, _)| small.clone())
            .unwrap_or_default(),
        large_icon: icons
            .get(&card.handle)
            .map(|(.., large)| large.clone())
            .unwrap_or_default(),
        name,
        number,
        size: size(card.width, card.height),
        rate: Default::default(),
        aspect: Default::default(),
        minimized: card.minimized,
        chosen: card.chosen,
    }
}

/// Shows the panel's Linux card.
pub fn show_cast(app: &AppWindow, panel: Panel, card: Option<&CastCard>, image: &slint::Image) {
    let model = match card {
        Some(card) => RecordCast {
            shown: true,
            image: image.clone(),
            name: card.name.as_str().into(),
            window: card.window,
            size: card.size.map(|(w, h)| format!("{w} × {h}")).unwrap_or_default().into(),
            chosen: card.chosen,
        },
        None => RecordCast::default(),
    };
    match panel {
        Panel::Record => Record::get(app).set_cast(model),
        Panel::Stream => Stream::get(app).set_cast(model),
    }
}

/// Shows whether the panel's picker is open.
pub fn show_casting(app: &AppWindow, panel: Panel, asking: bool) {
    match panel {
        Panel::Record => Record::get(app).set_casting(asking),
        Panel::Stream => Stream::get(app).set_casting(asking),
    }
}

/// The desktop has no ScreenCast portal: the panel's tab says so (FR-010).
pub fn set_unavailable(app: &AppWindow, panel: Panel) {
    match panel {
        Panel::Record => Record::get(app).set_cast_available(false),
        Panel::Stream => Stream::get(app).set_cast_available(false),
    }
}

/// A shown name as the card's `name` and `number` ("Screen N" is translated in Slint).
fn shown_name(name: &ShownName) -> (slint::SharedString, i32) {
    match name {
        ShownName::Given(text) => (text.as_str().into(), 0),
        ShownName::ScreenNumber(n) => (Default::default(), i32::try_from(*n).unwrap_or(i32::MAX)),
        // The portal's names show on Linux's card, never here.
        ShownName::Screen | ShownName::Window => (Default::default(), 0),
    }
}

/// "1920 × 1080".
fn size(width: u32, height: u32) -> slint::SharedString {
    format!("{width} × {height}").into()
}

pub fn image(rgba: &Rgba) -> slint::Image {
    slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
        &rgba.pixels,
        rgba.width,
        rgba.height,
    ))
}
