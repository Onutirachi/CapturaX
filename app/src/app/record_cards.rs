//! The Record panel's **Screens** and **Windows** tabs (recording T041, FR-006, FR-008, FR-009,
//! FR-011a): the lists, read on a worker thread while their tab shows (windows every 2 s, screens
//! every 3 s) with the cards keeping their places; the preview images of the shown tab's items
//! (`platform::capture::Thumbnails`, nothing captured while no card tab shows); the picks and the
//! **Title bar** switch. The cards come from app/src/record_panel.rs. The tabs exist where the
//! platform lists screens and windows (Windows); Linux has its portal tab (T042).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use platform::capture::{Rgba, Screen, Thumbnail, Thumbnails, Window};
use slint::{ComponentHandle, Global};

use super::{App, UserEvent};
use crate::record_panel::{self, ScreenCard, SourceTab, WindowCard};
use crate::recording::ShownName;
use crate::ui::{Record, RecordCard, RecordCategory};

/// How often the shown tab's list is read again (FR-009).
const WINDOWS_EVERY: Duration = Duration::from_secs(2);
const SCREENS_EVERY: Duration = Duration::from_secs(3);

/// The card's measures (record-panel.slint), logical pixels: the app icon on the name line and in
/// a minimized window's image box, the image box's corner radius.
const NAME_ICON: f32 = 18.0;
const MINIMIZED_ICON: f32 = 40.0;
const IMAGE_RADIUS: f32 = 8.0;

/// What the Screens and Windows tabs ask (indexes into the cards last shown).
#[derive(Debug, Clone, Copy)]
pub enum CardsUi {
    /// The panel opened or closed, or another category or tab shows.
    ViewChanged,
    Screen(usize),
    Window(usize),
    TitleBar(bool),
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
    /// The card tab that shows, if any.
    shown: Option<SourceTab>,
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
    pub(super) fn record_cards_event(&mut self, event: CardsEvent) {
        match event {
            CardsEvent::Ui(CardsUi::ViewChanged) => {
                self.cards_view_changed();
                self.cast_view_changed();
                self.apps_view_changed();
            }
            CardsEvent::Ui(CardsUi::Screen(index)) => self.pick_record_screen(index),
            CardsEvent::Ui(CardsUi::Window(index)) => self.pick_record_window(index),
            CardsEvent::Ui(CardsUi::TitleBar(on)) => {
                if self.recordings.machine.is_idle() {
                    self.store.update(|s| s.recording.title_bar = on);
                }
                Record::get(&self.ui.app).set_title_bar(self.store.get().recording.title_bar);
            }
            CardsEvent::Screens(screens) => {
                self.cards.listing = false;
                let screens = record_panel::by_place(screens);
                self.cards.screens = record_panel::keep_places(&self.cards.screens, screens, |s| s.path.clone());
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
                self.cards.windows = record_panel::keep_places(&self.cards.windows, windows, |w| w.handle);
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
                    self.show_record_cards();
                }
            }
        }
    }

    /// A list came back: the cards and the preview images follow it.
    fn listed(&mut self) {
        self.show_record_cards();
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
                        let small = image(&record_panel::shrink_icon(icon, pixels(NAME_ICON)));
                        let large = image(&record_panel::shrink_icon(icon, pixels(MINIMIZED_ICON)));
                        icons.insert(window.handle, (icon.clone(), small, large));
                    }
                }
                None => {
                    icons.remove(&window.handle);
                }
            }
        }
    }

    /// The panel's view changed: a card tab that starts showing shows the cards it has at once,
    /// reads its list and takes its images; one that stops showing stops both (FR-009).
    fn cards_view_changed(&mut self) {
        let record = Record::get(&self.ui.app);
        let shown = if record.get_card_tabs() {
            record_panel::shown_tab(
                self.ui.app.get_record_open(),
                record.get_category() == RecordCategory::Source,
                SourceTab::at(record.get_source_tab()),
            )
        } else {
            None
        };
        if shown == self.cards.shown {
            return;
        }
        self.cards.shown = shown;
        match shown {
            Some(tab) => {
                self.show_record_cards();
                self.list_cards(tab);
            }
            None => self.cards.next_list = None,
        }
        self.sync_thumbnails();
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
            let _ = proxy.send_event(UserEvent::RecordCards(event));
        });
        match spawned {
            Ok(_) => self.cards.listing = true,
            Err(err) => log::warn!("record panel: the source list did not start: {err}"),
        }
    }

    /// The shown tab's list is read again when its time comes (FR-009).
    pub(super) fn tick_cards(&mut self, now: Instant) {
        if let (Some(tab), Some(at)) = (self.cards.shown, self.cards.next_list)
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
        let items = record_panel::thumbnail_items(self.cards.shown, &self.cards.screens, &self.cards.windows);
        if items == self.cards.items {
            return;
        }
        if self.cards.thumbnails.is_none() && !items.is_empty() {
            let proxy = self.proxy.clone();
            self.cards.thumbnails = Some(Thumbnails::start(move |item, rgba| {
                let _ = proxy.send_event(UserEvent::RecordCards(CardsEvent::Image(item, rgba)));
            }));
        }
        if let Some(thumbnails) = &self.cards.thumbnails {
            thumbnails.set(items.clone());
        }
        self.cards.items = items;
    }

    /// A preview image with its corners round as the card's image box shows them.
    fn thumbnail_image(&self, mut rgba: Rgba) -> slint::Image {
        let box_width = Record::get(&self.ui.app).get_card_image_width();
        let radius = record_panel::image_radius(rgba.width, rgba.height, box_width, IMAGE_RADIUS);
        record_panel::round_corners(&mut rgba, radius);
        image(&rgba)
    }

    /// Shows the cards of both tabs (FR-008) from the lists, the choices and the images.
    pub(super) fn show_record_cards(&mut self) {
        let window = self.recordings.window;
        let settings = self.store.get();
        let screens = record_panel::screen_cards(&self.cards.screens, window.is_some(), &settings);
        let windows = record_panel::window_cards(&self.cards.windows, window);
        let record = Record::get(&self.ui.app);
        let model: Vec<RecordCard> = screens.iter().map(|card| self.screen_card(card)).collect();
        crate::ui::sync_rows(&record.get_screens(), model, |m| record.set_screens(m));
        let model: Vec<RecordCard> = windows.iter().map(|card| self.window_card(card)).collect();
        crate::ui::sync_rows(&record.get_windows(), model, |m| record.set_windows(m));
        // Linux's card: chosen or not follows the same choices.
        self.show_cast_card();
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
        self.show_record_cards();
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
                record_panel::window_audio(&self.store.get().recording, &key, name.as_deref());
            self.show_record_audio();
        }
        self.show_record_cards();
        self.show_record_devices();
    }
}

/// Sets the tabs' starting state (FR-014, FR-011a): whether they exist, the tab the panel opens
/// on, the Title bar switch.
pub(super) fn init(record: &Record<'_>, settings: &settings::Settings) {
    let card_tabs = platform::IS_WINDOWS;
    record.set_card_tabs(card_tabs);
    record.set_title_bar(settings.recording.title_bar);
    if card_tabs {
        let tab = record_panel::initial_tab(settings, &platform::capture::screens());
        record.set_source_tab(tab.index());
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
        // The portal's names show on Linux's card (app/src/app/record_portal.rs), never here.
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
