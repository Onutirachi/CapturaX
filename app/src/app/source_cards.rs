//! The **Screens** and **Windows** tabs of the Record panel (recording T041, FR-006, FR-008,
//! FR-009, FR-011a) and of the Stream panel (direct link T047, FR-007): the lists, read on a
//! worker thread while a card tab shows (windows every 2 s, screens every 3 s) with the cards
//! keeping their places; the preview images of the shown tab's items
//! (`platform::capture::Thumbnails`, nothing captured while no card tab shows); the picks and the
//! **Title bar** switch. Only one panel is open at a time, so one list and one set of images serve
//! both; each panel's cards mark its own choice. The cards come from app/src/panel_common.rs. The
//! tabs exist where the platform lists screens and windows (Windows); Linux has its portal tab
//! (app/src/app/source_portal.rs).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use platform::capture::{Rgba, Screen, Thumbnail, Thumbnails, Window};
use slint::{ComponentHandle, Global};

use super::{App, UserEvent};
use crate::panel_common::{self, Panel, ScreenCard, SourceTab, WindowCard};
use crate::recording::ShownName;
use crate::ui::{Record, RecordCard, RecordCategory, Stream, StreamCategory};

/// How often the shown tab's list is read again (FR-009).
const WINDOWS_EVERY: Duration = Duration::from_secs(2);
const SCREENS_EVERY: Duration = Duration::from_secs(3);

/// The card's measures (source-cards.slint), logical pixels: the app icon on the name line and in
/// a minimized window's image box, the image box's corner radius.
const NAME_ICON: f32 = 18.0;
const MINIMIZED_ICON: f32 = 40.0;
const IMAGE_RADIUS: f32 = 8.0;

/// What the Screens and Windows tabs ask (indexes into the cards last shown).
#[derive(Debug, Clone, Copy)]
pub enum CardsUi {
    /// A panel opened or closed, or another category or tab shows.
    ViewChanged,
    Screen(Panel, usize),
    Window(Panel, usize),
    TitleBar(Panel, bool),
}

/// The tabs' events: the UI's, the lists read on the worker, a preview image taken.
#[derive(Debug, Clone)]
pub enum CardsEvent {
    Ui(CardsUi),
    Screens(Vec<Screen>),
    Windows(Vec<Window>),
    Image(Thumbnail, Rgba),
}

/// The tabs' state on the main thread.
#[derive(Default)]
pub struct Cards {
    /// The card tab that shows, if any, and its panel.
    shown: Option<(Panel, SourceTab)>,
    /// The lists in the cards' places.
    screens: Vec<Screen>,
    windows: Vec<Window>,
    /// A list is being read on the worker.
    listing: bool,
    /// When the shown tab's list is read again.
    next_list: Option<Instant>,
    /// Started the first time a card tab shows.
    thumbnails: Option<Thumbnails>,
    /// The items last handed to `thumbnails`.
    items: Vec<Thumbnail>,
    /// The last preview image of each listed item.
    images: HashMap<Thumbnail, slint::Image>,
    /// Each listed window's app icon: the pixels it was made from, then the name line's and the
    /// minimized image's sizes.
    icons: HashMap<u64, (Rgba, slint::Image, slint::Image)>,
    /// The window's scale factor the icons were shrunk for.
    icon_scale: f32,
}

impl App {
    pub(super) fn source_cards_event(&mut self, event: CardsEvent) {
        match event {
            CardsEvent::Ui(CardsUi::ViewChanged) => {
                self.cards_view_changed();
                self.cast_view_changed();
                self.apps_view_changed();
            }
            CardsEvent::Ui(CardsUi::Screen(Panel::Record, index)) => self.pick_record_screen(index),
            CardsEvent::Ui(CardsUi::Window(Panel::Record, index)) => self.pick_record_window(index),
            CardsEvent::Ui(CardsUi::Screen(Panel::Stream, index)) => self.pick_stream_screen(index),
            CardsEvent::Ui(CardsUi::Window(Panel::Stream, index)) => self.pick_stream_window(index),
            CardsEvent::Ui(CardsUi::TitleBar(Panel::Record, on)) => {
                if self.recordings.machine.is_idle() {
                    self.store.update(|s| s.recording.title_bar = on);
                }
                Record::get(&self.ui.app).set_title_bar(self.store.get().recording.title_bar);
            }
            // Never locked; a live that runs keeps its session until Apply (FR-006).
            CardsEvent::Ui(CardsUi::TitleBar(Panel::Stream, on)) => {
                self.store.update(|s| s.live.title_bar = on);
                Stream::get(&self.ui.app).set_title_bar(self.store.get().live.title_bar);
                self.show_pending();
            }
            CardsEvent::Screens(screens) => {
                self.cards.listing = false;
                let screens = panel_common::by_place(screens);
                self.cards.screens = panel_common::keep_places(&self.cards.screens, screens, |s| s.path.clone());
                let listed: Vec<Thumbnail> = self
                    .cards
                    .screens
                    .iter()
                    .map(|s| Thumbnail::Screen(s.path.clone()))
                    .collect();
                self.cards
                    .images
                    .retain(|item, _| !matches!(item, Thumbnail::Screen(_)) || listed.contains(item));
                self.listed();
            }
            CardsEvent::Windows(windows) => {
                self.cards.listing = false;
                self.cards.windows = panel_common::keep_places(&self.cards.windows, windows, |w| w.handle);
                self.keep_icons();
                let Cards { images, windows, .. } = &mut self.cards;
                images.retain(|item, _| match item {
                    Thumbnail::Window(handle) => windows.iter().any(|w| w.handle == *handle),
                    Thumbnail::Screen(_) => true,
                });
                self.listed();
            }
            CardsEvent::Image(item, rgba) => {
                let listed = match &item {
                    Thumbnail::Screen(path) => self.cards.screens.iter().any(|s| &s.path == path),
                    Thumbnail::Window(handle) => self.cards.windows.iter().any(|w| w.handle == *handle),
                };
                // An image of an item no longer listed, or taken after its tab closed, is dropped.
                if listed && self.cards.items.contains(&item) {
                    let image = self.thumbnail_image(rgba);
                    self.cards.images.insert(item, image);
                    self.show_source_cards();
                }
            }
        }
    }

    /// A list came back: the cards and the preview images follow it.
    fn listed(&mut self) {
        self.show_source_cards();
        self.sync_thumbnails();
    }

    /// Converts the icons of new windows, or windows whose icon changed; drops those of windows
    /// gone.
    fn keep_icons(&mut self) {
        let scale = self.ui.app.window().scale_factor();
        let Cards {
            icons,
            windows,
            icon_scale,
            ..
        } = &mut self.cards;
        if *icon_scale != scale {
            icons.clear();
            *icon_scale = scale;
        }
        icons.retain(|handle, _| windows.iter().any(|w| w.handle == *handle));
        let pixels = |logical: f32| (logical * scale).round() as u32;
        for window in windows.iter() {
            match &window.icon {
                Some(icon) => {
                    if icons.get(&window.handle).is_none_or(|(old, ..)| old != icon) {
                        let small = image(&panel_common::shrink_icon(icon, pixels(NAME_ICON)));
                        let large = image(&panel_common::shrink_icon(icon, pixels(MINIMIZED_ICON)));
                        icons.insert(window.handle, (icon.clone(), small, large));
                    }
                }
                None => {
                    icons.remove(&window.handle);
                }
            }
        }
    }

    /// A panel's view changed: a card tab that starts showing shows the cards it has at once,
    /// reads its list and takes its images; one that stops showing stops both (FR-009). Only one
    /// panel is open at a time, so at most one card tab shows.
    fn cards_view_changed(&mut self) {
        let shown = self.shown_card_tab();
        if shown == self.cards.shown {
            return;
        }
        let tab = shown.map(|(_, tab)| tab);
        let was = self.cards.shown.map(|(_, tab)| tab);
        self.cards.shown = shown;
        match tab {
            Some(tab) => {
                self.show_source_cards();
                // Another panel on the same tab keeps the list it has and its schedule.
                if was != Some(tab) {
                    self.list_cards(tab);
                }
            }
            None => self.cards.next_list = None,
        }
        self.sync_thumbnails();
    }

    /// The card tab that shows now: the Record panel's or the Stream panel's, open on Source with
    /// Screens or Windows chosen.
    fn shown_card_tab(&self) -> Option<(Panel, SourceTab)> {
        let record = Record::get(&self.ui.app);
        if record.get_card_tabs()
            && let Some(tab) = panel_common::shown_tab(
                self.ui.app.get_record_open(),
                record.get_category() == RecordCategory::Source,
                SourceTab::at(record.get_source_tab()),
            )
        {
            return Some((Panel::Record, tab));
        }
        let stream = Stream::get(&self.ui.app);
        if stream.get_card_tabs()
            && let Some(tab) = panel_common::shown_tab(
                self.ui.app.get_stream_open(),
                stream.get_category() == StreamCategory::Source,
                SourceTab::at(stream.get_source_tab()),
            )
        {
            return Some((Panel::Stream, tab));
        }
        None
    }

    /// Reads the tab's list on a worker thread; the next read is scheduled from now.
    fn list_cards(&mut self, tab: SourceTab) {
        self.cards.next_list = Some(Instant::now() + every(tab));
        if self.cards.listing {
            return;
        }
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("source-list".into()).spawn(move || {
            let event = match tab {
                SourceTab::Screens => CardsEvent::Screens(platform::capture::screens()),
                SourceTab::Windows | SourceTab::Devices => CardsEvent::Windows(platform::capture::windows()),
            };
            let _ = proxy.send_event(UserEvent::SourceCards(event));
        });
        match spawned {
            Ok(_) => self.cards.listing = true,
            Err(err) => log::warn!("source cards: the list did not start: {err}"),
        }
    }

    /// The shown tab's list is read again when its time comes (FR-009).
    pub(super) fn tick_cards(&mut self, now: Instant) {
        if let (Some((_, tab)), Some(at)) = (self.cards.shown, self.cards.next_list)
            && now >= at
        {
            self.list_cards(tab);
        }
    }

    pub(super) fn cards_wake(&self) -> Option<Instant> {
        self.cards.shown.and(self.cards.next_list)
    }

    /// Hands the shown tab's items to the preview images' worker, empty when no card tab shows
    /// (FR-009); the worker starts the first time it has items.
    fn sync_thumbnails(&mut self) {
        let items = panel_common::thumbnail_items(
            self.cards.shown.map(|(_, tab)| tab),
            &self.cards.screens,
            &self.cards.windows,
        );
        if items == self.cards.items {
            return;
        }
        if self.cards.thumbnails.is_none() && !items.is_empty() {
            let proxy = self.proxy.clone();
            self.cards.thumbnails = Some(Thumbnails::start(move |item, rgba| {
                let _ = proxy.send_event(UserEvent::SourceCards(CardsEvent::Image(item, rgba)));
            }));
        }
        if let Some(thumbnails) = &self.cards.thumbnails {
            thumbnails.set(items.clone());
        }
        self.cards.items = items;
    }

    /// A preview image with its corners round as the card's image box shows them (the shown
    /// panel's grid; both panels are as wide).
    fn thumbnail_image(&self, mut rgba: Rgba) -> slint::Image {
        let box_width = match self.cards.shown {
            Some((Panel::Stream, _)) => Stream::get(&self.ui.app).get_card_image_width(),
            _ => Record::get(&self.ui.app).get_card_image_width(),
        };
        let radius = panel_common::image_radius(rgba.width, rgba.height, box_width, IMAGE_RADIUS);
        panel_common::round_corners(&mut rgba, radius);
        image(&rgba)
    }

    /// Shows the cards of both tabs in both panels (FR-008) from the lists, each panel's choices
    /// and the images.
    pub(super) fn show_source_cards(&mut self) {
        let settings = self.store.get();
        let record = Record::get(&self.ui.app);
        let window = self.recordings.window;
        let screens = panel_common::screen_cards(&self.cards.screens, window.is_some(), &settings.recording);
        let windows = panel_common::window_cards(&self.cards.windows, window);
        let model: Vec<RecordCard> = screens.iter().map(|card| self.screen_card(card)).collect();
        crate::ui::sync_rows(&record.get_screens(), model, |m| record.set_screens(m));
        let model: Vec<RecordCard> = windows.iter().map(|card| self.window_card(card)).collect();
        crate::ui::sync_rows(&record.get_windows(), model, |m| record.set_windows(m));
        let stream = Stream::get(&self.ui.app);
        let window = self.lives.window;
        let screens = panel_common::screen_cards(&self.cards.screens, window.is_some(), &settings.live);
        let windows = panel_common::window_cards(&self.cards.windows, window);
        let model: Vec<RecordCard> = screens.iter().map(|card| self.screen_card(card)).collect();
        crate::ui::sync_rows(&stream.get_screens(), model, |m| stream.set_screens(m));
        let model: Vec<RecordCard> = windows.iter().map(|card| self.window_card(card)).collect();
        crate::ui::sync_rows(&stream.get_windows(), model, |m| stream.set_windows(m));
        // Linux's cards: chosen or not follows the same choices.
        self.show_cast_card(Panel::Record);
        self.show_cast_card(Panel::Stream);
    }

    fn screen_card(&self, card: &ScreenCard) -> RecordCard {
        let (name, number) = shown_name(&card.name);
        let aspect = capture::tags::aspect(card.width, card.height);
        RecordCard {
            image: self
                .cards
                .images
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

    fn window_card(&self, card: &WindowCard) -> RecordCard {
        let (name, number) = shown_name(&card.name);
        RecordCard {
            image: if card.minimized {
                slint::Image::default()
            } else {
                self.cards
                    .images
                    .get(&Thumbnail::Window(card.handle))
                    .cloned()
                    .unwrap_or_default()
            },
            icon: self
                .cards
                .icons
                .get(&card.handle)
                .map(|(_, small, _)| small.clone())
                .unwrap_or_default(),
            large_icon: self
                .cards
                .icons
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

    /// A screen picked: saved as the recording's source (FR-008, FR-014); a window picked before
    /// is dropped. Refused while recording (FR-004).
    fn pick_record_screen(&mut self, index: usize) {
        if !self.recordings.machine.is_idle() {
            return;
        }
        let Some(path) = self.cards.screens.get(index).map(|s| s.path.clone()) else {
            return;
        };
        self.drop_record_window();
        self.store.update(|s| {
            s.recording.source = settings::RecordSource::Screen;
            s.recording.screen = path;
        });
        self.show_source_cards();
        self.show_record_devices();
    }

    /// A window picked: recorded until another choice or the app's end, never saved; the saved
    /// choice becomes the device, so the next run starts on it (FR-014, data-model.md). The Audio
    /// list becomes the window's app alone, unsaved; another window starts again from its own app
    /// (FR-018a). Refused while recording (FR-004).
    fn pick_record_window(&mut self, index: usize) {
        if !self.recordings.machine.is_idle() {
            return;
        }
        let Some((handle, key)) = self.cards.windows.get(index).map(|w| (w.handle, w.app.clone())) else {
            return;
        };
        let same = self.recordings.window == Some(handle);
        self.recordings.window = Some(handle);
        self.store
            .update(|s| s.recording.source = settings::RecordSource::Device);
        if !same {
            let name = self.running_app_name(&key);
            self.recordings.window_audio =
                crate::record_panel::window_audio(&self.store.get().recording, &key, name.as_deref());
            self.show_record_audio();
        }
        self.show_source_cards();
        self.show_record_devices();
    }

    /// A screen picked in the Stream panel: saved as the live's source (FR-007), the picked window
    /// forgotten. Never refused: a live that runs keeps its source until Apply (FR-006).
    fn pick_stream_screen(&mut self, index: usize) {
        let Some(path) = self.cards.screens.get(index).map(|s| s.path.clone()) else {
            return;
        };
        self.pick_live_screen(&path);
        self.show_source_cards();
        self.show_stream_devices();
    }

    /// A window picked in the Stream panel: the live's source until another choice or the app's
    /// end, never saved (FR-007, as recording FR-014).
    fn pick_stream_window(&mut self, index: usize) {
        let Some((handle, key)) = self.cards.windows.get(index).map(|w| (w.handle, w.app.clone())) else {
            return;
        };
        self.pick_live_window(handle, &key);
        self.show_source_cards();
        self.show_stream_devices();
    }
}

/// Sets the tabs' starting state in both panels (FR-014, FR-011a; direct link FR-007): whether
/// they exist, the tab each panel opens on, the Title bar switches.
pub(super) fn init(record: &Record<'_>, stream: &Stream<'_>, settings: &settings::Settings) {
    let card_tabs = platform::IS_WINDOWS;
    record.set_card_tabs(card_tabs);
    record.set_title_bar(settings.recording.title_bar);
    stream.set_card_tabs(card_tabs);
    stream.set_title_bar(settings.live.title_bar);
    if card_tabs {
        let screens = platform::capture::screens();
        record.set_source_tab(panel_common::initial_tab(&settings.recording, &screens).index());
        stream.set_source_tab(panel_common::initial_tab(&settings.live, &screens).index());
    }
}

/// The tab's list period.
fn every(tab: SourceTab) -> Duration {
    match tab {
        SourceTab::Screens => SCREENS_EVERY,
        SourceTab::Windows | SourceTab::Devices => WINDOWS_EVERY,
    }
}

/// A shown name as the card's `name` and `number` ("Screen N" is translated in Slint).
fn shown_name(name: &ShownName) -> (slint::SharedString, i32) {
    match name {
        ShownName::Given(text) => (text.as_str().into(), 0),
        ShownName::ScreenNumber(n) => (Default::default(), i32::try_from(*n).unwrap_or(i32::MAX)),
        // The portal's names show on Linux's card (app/src/app/source_portal.rs), never here.
        ShownName::Screen | ShownName::Window => (Default::default(), 0),
    }
}

/// "1920 × 1080".
fn size(width: u32, height: u32) -> slint::SharedString {
    format!("{width} × {height}").into()
}

pub(super) fn image(rgba: &Rgba) -> slint::Image {
    slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
        &rgba.pixels,
        rgba.width,
        rgba.height,
    ))
}
