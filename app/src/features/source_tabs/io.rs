//! The source tabs' executor: the lists' worker, the preview images' worker and the images and
//! icons it made (Windows); each panel's portal session, its stream and the session taking the
//! card's image (Linux). `App` routes a portal session's events by serial through it and takes the
//! panel's stream for Start or Go live, until the recording and the live move (plan steps 9 and
//! 10); a stream a recording or live let go of while alive comes back from the cast service.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use capture::{ScreenSession, ScreenSource, Tap};
use platform::capture::{Rgba, Thumbnail, Thumbnails};
use platform::screencast::{Cast, CastEvent, CastKind, ScreenCast};

use super::logic::{Command, Event, Stream};
use super::ui::{self, CAST_IMAGE, IMAGE_RADIUS, Icon, MINIMIZED_ICON, NAME_ICON};
use crate::app::UserEvent;
use crate::core::Msg;
use crate::features::Shared;
use crate::features::screen_source::logic::CastNews;
use crate::panels::Panel;
use crate::panels::cards::{self, SourceTab};
use crate::services::cast::{Handed, OpenCast};

/// A picker open, or a saved source being restored.
struct Asking {
    serial: u64,
    cast: ScreenCast,
    /// The stream, once the portal started it.
    stream: Option<Cast>,
}

impl Asking {
    fn close(self) {
        let Asking { mut cast, stream, .. } = self;
        drop(stream);
        cast.close();
    }
}

/// The session that takes the card's image.
struct Shot {
    number: u64,
    session: ScreenSession,
    _tap: Tap,
}

impl Shot {
    fn close(self) {
        drop(self._tap);
        self.session.close();
    }
}

/// One panel's portal handles.
#[derive(Default)]
struct Portal {
    asking: Option<Asking>,
    open: Option<OpenCast>,
    shot: Option<Shot>,
    /// The card's image.
    image: slint::Image,
    /// A stream a recording or live handed back, until the logic keeps or closes it.
    returned: Option<OpenCast>,
}

impl Portal {
    fn close_shot(&mut self) {
        if let Some(shot) = self.shot.take() {
            shot.close();
        }
    }
}

#[derive(Default)]
pub struct Io {
    /// Started the first time a card tab has items.
    thumbnails: Option<Thumbnails>,
    /// The last preview image of each listed item.
    images: HashMap<Thumbnail, slint::Image>,
    /// Each listed window's app icon.
    icons: HashMap<u64, Icon>,
    /// The window's scale factor the icons were shrunk for.
    icon_scale: f32,
    record: Portal,
    stream: Portal,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("thumbnails", &self.thumbnails.is_some())
            .field("images", &self.images.len())
            .field("icons", &self.icons.len())
            .finish()
    }
}

/// The panel's name in the log.
fn who(panel: Panel) -> &'static str {
    match panel {
        Panel::Record => "record panel",
        Panel::Stream => "stream panel",
    }
}

const PANELS: [Panel; 2] = [Panel::Record, Panel::Stream];

impl Io {
    fn portal(&mut self, panel: Panel) -> &mut Portal {
        match panel {
            Panel::Record => &mut self.record,
            Panel::Stream => &mut self.stream,
        }
    }

    fn get(&self, panel: Panel) -> &Portal {
        match panel {
            Panel::Record => &self.record,
            Panel::Stream => &self.stream,
        }
    }

    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::List(tab) => return list(tab, shared),
            Command::Thumbnails(items) => {
                if self.thumbnails.is_none() && !items.is_empty() {
                    let proxy = shared.proxy.clone();
                    self.thumbnails = Some(Thumbnails::start(move |item, rgba| {
                        let _ = proxy.send_event(Msg::SourceTabs(Event::Image(item, rgba)));
                    }));
                }
                if let Some(thumbnails) = &self.thumbnails {
                    thumbnails.set(items);
                }
            }
            Command::Prune(listed) => self.images.retain(|item, _| listed.contains(item)),
            Command::Icons(windows) => self.keep_icons(windows, ui::scale(&shared.ui.app)),
            Command::KeepImage { item, mut rgba, panel } => {
                let width = ui::card_image_width(&shared.ui.app, panel);
                let radius = cards::image_radius(rgba.width, rgba.height, width, IMAGE_RADIUS);
                cards::round_corners(&mut rgba, radius);
                self.images.insert(item, ui::image(&rgba));
            }
            Command::ShowCards(cards) => {
                ui::show_cards(&shared.ui.app, &cards, &self.images, &self.icons);
            }
            Command::Ask { panel, token, picker } => self.ask(panel, token, picker, shared),
            Command::CloseAsking(panel) => {
                if let Some(asking) = self.portal(panel).asking.take() {
                    asking.close();
                }
            }
            Command::Opened(panel) => {
                let portal = self.portal(panel);
                portal.close_shot();
                if let Some(open) = portal.open.take() {
                    open.close();
                }
                match portal.asking.take() {
                    Some(Asking {
                        serial,
                        cast,
                        stream: Some(stream),
                    }) => portal.open = Some(OpenCast { serial, cast, stream }),
                    Some(asking) => asking.close(),
                    None => {}
                }
            }
            Command::Unavailable(panel) => ui::set_unavailable(&shared.ui.app, panel),
            Command::CloseOpen(panel) => {
                let portal = self.portal(panel);
                portal.close_shot();
                if let Some(open) = portal.open.take() {
                    open.close();
                }
            }
            Command::Close(panel) => {
                let portal = self.portal(panel);
                if let Some(asking) = portal.asking.take() {
                    asking.close();
                }
                portal.close_shot();
                if let Some(open) = portal.open.take() {
                    log::info!("{}: portal session {} closed", who(panel), open.serial);
                    open.close();
                }
            }
            Command::TakeImage(panel) => self.take_image(panel, shared),
            Command::CloseShot(panel) => self.portal(panel).close_shot(),
            Command::KeepCastImage(panel, still) => {
                let mut rgba = Rgba {
                    width: still.width,
                    height: still.height,
                    pixels: still.rgba(),
                };
                let radius = cards::image_radius(rgba.width, rgba.height, CAST_IMAGE, IMAGE_RADIUS);
                cards::round_corners(&mut rgba, radius);
                self.portal(panel).image = ui::image(&rgba);
            }
            Command::ClearCastImage(panel) => self.portal(panel).image = slint::Image::default(),
            Command::Lend(panel) => {
                if let Some(open) = self.take(panel) {
                    shared.casts.lend(panel, open);
                }
            }
            Command::Discard(panel) => {
                if let Some(open) = shared.casts.take(panel) {
                    open.close();
                }
            }
            Command::TakeBack(panel) => {
                if let Some(open) = shared.casts.take(panel) {
                    return vec![Event::HandedBack(panel, self.hand_back(panel, open))];
                }
            }
            Command::KeepHandedBack(panel) => {
                let portal = self.portal(panel);
                if let Some(open) = portal.returned.take() {
                    log::info!("{}: keeps portal session {}", who(panel), open.serial);
                    portal.open = Some(open);
                }
            }
            Command::CloseHandedBack(panel) => {
                if let Some(open) = self.portal(panel).returned.take() {
                    open.close();
                }
            }
            Command::ShowCast(panel, card) => {
                ui::show_cast(&shared.ui.app, panel, card.as_ref(), &self.get(panel).image);
                shared.request_redraw();
            }
            Command::ShowCasting(panel, asking) => ui::show_casting(&shared.ui.app, panel, asking),
            Command::ShowCastTab(panel) => {
                let window = ui::show_cast_tab(&shared.ui.app, panel);
                shared.request_redraw();
                return vec![Event::CastTabShown {
                    view: ui::view(&shared.ui.app),
                    window,
                }];
            }
        }
        Vec::new()
    }

    /// Converts the icons of new windows, or windows whose icon changed; drops those of windows
    /// gone.
    fn keep_icons(&mut self, windows: Vec<(u64, Option<Rgba>)>, scale: f32) {
        if self.icon_scale != scale {
            self.icons.clear();
            self.icon_scale = scale;
        }
        self.icons
            .retain(|handle, _| windows.iter().any(|(listed, _)| listed == handle));
        let pixels = |logical: f32| (logical * scale).round() as u32;
        for (handle, icon) in windows {
            match icon {
                Some(icon) => {
                    if self.icons.get(&handle).is_none_or(|(old, ..)| *old != icon) {
                        let small = ui::image(&cards::shrink_icon(&icon, pixels(NAME_ICON)));
                        let large = ui::image(&cards::shrink_icon(&icon, pixels(MINIMIZED_ICON)));
                        self.icons.insert(handle, (icon, small, large));
                    }
                }
                None => {
                    self.icons.remove(&handle);
                }
            }
        }
    }

    /// Opens the portal: the picker (`token` None), or a restore by the saved token. Its serial
    /// comes from the source hub's counter, shared with the recording's and the live's casts.
    fn ask(&mut self, panel: Panel, token: Option<String>, picker: bool, shared: &mut Shared) {
        let serial = shared.sources.next_number();
        let proxy = shared.proxy.clone();
        let cast = ScreenCast::start(token, move |event| {
            let _ = proxy.send_event(UserEvent::Cast {
                serial,
                event: Handed::new(event),
            });
        });
        log::info!(
            "{}: portal session {serial} {}",
            who(panel),
            if picker {
                "shows the picker"
            } else {
                "restores the saved source"
            }
        );
        self.portal(panel).asking = Some(Asking {
            serial,
            cast,
            stream: None,
        });
    }

    /// Opens the session that takes the card's image from the open stream, at the image box's
    /// pixels; its first frame becomes the image.
    fn take_image(&mut self, panel: Panel, shared: &mut Shared) {
        let Some(open) = &self.get(panel).open else {
            return;
        };
        let source = ScreenSource::Portal {
            fd: open.stream.raw_fd(),
            node: open.stream.node,
        };
        let (width, height) = cards::cast_image_size(CAST_IMAGE, ui::scale(&shared.ui.app));
        let number = shared.sources.next_number();
        let events = shared.proxy.clone();
        let session = ScreenSession::open(
            source,
            width,
            height,
            crate::features::recording::logic::FALLBACK_FPS,
            number,
            move |event| {
                let _ = events.send_event(Msg::SourceTabs(Event::Shot { panel, number, event }));
            },
        );
        let taken = Arc::new(AtomicBool::new(false));
        let proxy = shared.proxy.clone();
        let tap = session.tap(1, move |buffer, _| {
            if taken.swap(true, Ordering::SeqCst) {
                return;
            }
            let still = capture::screen::still_of(&buffer, width, height);
            let _ = proxy.send_event(Msg::SourceTabs(Event::ShotFrame { panel, number, still }));
        });
        self.portal(panel).shot = Some(Shot {
            number,
            session,
            _tap: tap,
        });
    }

    /// Whether `event` is for the logic: an event of a closed image session is dropped.
    pub fn current(&self, event: &Event) -> bool {
        match event {
            Event::Shot { panel, number, .. } | Event::ShotFrame { panel, number, .. } => self
                .get(*panel)
                .shot
                .as_ref()
                .is_some_and(|shot| shot.number == *number),
            _ => true,
        }
    }

    /// An event of portal session `serial` as the logic's event, when it is a panel's: the
    /// picker's or the restore's answer (its stream kept until the logic takes it), else its open
    /// stream's end (None: another event of it, only logged). Else the event back (the recording's
    /// or the live's).
    pub fn cast(&mut self, serial: u64, event: CastEvent) -> Result<Option<Event>, CastEvent> {
        for panel in PANELS {
            let portal = self.portal(panel);
            if let Some(asking) = portal.asking.as_mut().filter(|a| a.serial == serial) {
                let news = match event {
                    CastEvent::Started { cast, token } => {
                        log::info!(
                            "{}: portal session {serial} shares {:?} node {} ({}x{})",
                            who(panel),
                            cast.kind,
                            cast.node,
                            cast.width,
                            cast.height
                        );
                        let news = CastNews::Started {
                            name: crate::features::recording::logic::cast_name(cast.kind, &cast.name),
                            window: cast.kind == CastKind::Window,
                            size: (cast.width, cast.height),
                            token,
                        };
                        asking.stream = Some(cast);
                        news
                    }
                    CastEvent::Cancelled => CastNews::Cancelled,
                    CastEvent::Closed => CastNews::Closed,
                    CastEvent::Unavailable => CastNews::Unavailable,
                    CastEvent::Failed(text) => CastNews::Failed(text),
                };
                return Ok(Some(Event::Cast {
                    panel,
                    asked: true,
                    news,
                }));
            }
            if portal.open.as_ref().is_some_and(|open| open.serial == serial) {
                // Only its end matters: the shared window closed, or the system stopped the sharing.
                if !matches!(event, CastEvent::Closed) {
                    log::debug!("{}: portal session {serial}: {event:?}", who(panel));
                    return Ok(None);
                }
                log::info!("{}: portal session {serial} closed by the system", who(panel));
                return Ok(Some(Event::Cast {
                    panel,
                    asked: false,
                    news: CastNews::Closed,
                }));
            }
        }
        Err(event)
    }

    /// Start or Go live takes the panel's stream: no second portal session, no picker. The card's
    /// image session closes.
    fn take(&mut self, panel: Panel) -> Option<OpenCast> {
        let portal = self.portal(panel);
        portal.close_shot();
        let open = portal.open.take()?;
        log::info!("{}: takes the panel's portal session {}", who(panel), open.serial);
        Some(open)
    }

    /// A recording or live ended with its portal session alive: kept until the logic decides
    /// ([`Event::HandedBack`] with what this returns).
    fn hand_back(&mut self, panel: Panel, open: OpenCast) -> Stream {
        let stream = Stream {
            name: crate::features::recording::logic::cast_name(open.stream.kind, &open.stream.name),
            window: open.stream.kind == CastKind::Window,
            size: (open.stream.width, open.stream.height),
        };
        let portal = self.portal(panel);
        if let Some(old) = portal.returned.replace(open) {
            old.close();
        }
        stream
    }
}

/// Reads the tab's list on a worker thread; its answer comes as an event.
fn list(tab: SourceTab, shared: &Shared) -> Vec<Event> {
    let proxy = shared.proxy.clone();
    let spawned = std::thread::Builder::new().name("source-list".into()).spawn(move || {
        let event = match tab {
            SourceTab::Screens => Event::Screens(platform::capture::screens()),
            SourceTab::Windows | SourceTab::Devices => Event::Windows(platform::capture::windows()),
        };
        let _ = proxy.send_event(Msg::SourceTabs(event));
    });
    match spawned {
        Ok(_) => Vec::new(),
        Err(err) => {
            log::warn!("source cards: the list did not start: {err}");
            vec![Event::ListFailed]
        }
    }
}
