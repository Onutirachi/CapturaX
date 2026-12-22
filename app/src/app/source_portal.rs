//! The Linux **Screen or window** tab of the Record panel (recording T042, FR-006, FR-010, FR-014;
//! research R9) and of the Stream panel (direct link T047, FR-007), one state per panel: the
//! portal cannot tell that two picks are the same screen, so each panel keeps its own cast
//! (direct link FR-008, research R12). **Choose** (or **Change**) opens the system's picker at
//! once; a choice shows as a card with the first frame of its stream, its name or kind and
//! **Change**, and becomes the panel's source; cancelling keeps the previous one. The token the
//! portal returns is saved at every `Started` (`recording.portal_token`, `live.portal_token`). The
//! portal session (the "stream") stays open while the tab shows the card and Start or Go live
//! takes it over ([`App::take_panel_cast`]); a recording or live that ends hands it back while
//! the tab shows ([`App::give_back_cast`]); it closes when the tab stops showing and nothing uses
//! it.
//!
//! The card's image is taken by a short screen session on the cast, scaled into the image box's
//! own pixels and closed after its first frame. With a token saved, the first time the tab shows
//! in a run restores that source to show its card (maintainer, 2026-12-04): a valid token skips the
//! picker; a stale one shows it, and cancelling it leaves the tab on **Choose**. The image is kept
//! for the run. Where the desktop has no ScreenCast portal the tab says so (FR-010).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use capture::{ScreenEvent, ScreenSession, ScreenSource, Tap};
use platform::capture::Rgba;
use platform::screencast::{Cast, CastEvent, CastKind, ScreenCast};
use slint::{ComponentHandle, Global};

use super::screen_source::Handed;
use super::{App, UserEvent};
use crate::panel_common::{self, Panel};
use crate::recording::{self, ShownName};
use crate::services::screens::Consumer;
use crate::ui::{Record, RecordCast, RecordCategory, Stream, StreamCategory};

/// The card's image box width, logical pixels (source-cards.slint `Cards.cast-image`).
const CAST_IMAGE: f32 = 220.0;
/// The image box's corner radius, logical pixels.
const IMAGE_RADIUS: f32 = 8.0;

/// What a panel's tab asks.
#[derive(Debug, Clone, Copy)]
pub enum CastUi {
    /// **Choose** or **Change**.
    Choose,
    /// A click on the card.
    Picked,
}

/// A portal session with its stream (the remote's descriptor stays open as long as the session).
pub struct OpenCast {
    /// The portal session's number: its events carry it.
    pub serial: u64,
    pub cast: ScreenCast,
    pub stream: Cast,
}

impl OpenCast {
    /// The stream's descriptor, then the portal session.
    pub fn close(self) {
        let OpenCast { mut cast, stream, .. } = self;
        drop(stream);
        cast.close();
    }
}

/// A picker open, or a saved source being restored.
struct Asking {
    serial: u64,
    cast: ScreenCast,
    /// Opened by Choose or Change (the choice becomes the source); else a restore.
    picker: bool,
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

/// What the card shows, kept for the run.
struct Card {
    kind: CastKind,
    name: String,
    /// The source's own size, once known (the portal gives none for a window).
    size: Option<(u32, u32)>,
    image: slint::Image,
}

/// One panel's tab state on the main thread.
#[derive(Default)]
pub struct Portal {
    /// The tab shows (the panel open on Source, Screen or window).
    shown: bool,
    open: Option<OpenCast>,
    asking: Option<Asking>,
    shot: Option<Shot>,
    card: Option<Card>,
    /// The saved token was tried in this run.
    restored: bool,
}

/// Both panels' tabs.
#[derive(Default)]
pub struct Portals {
    record: Portal,
    stream: Portal,
}

impl Portals {
    fn get(&self, panel: Panel) -> &Portal {
        match panel {
            Panel::Record => &self.record,
            Panel::Stream => &self.stream,
        }
    }

    fn get_mut(&mut self, panel: Panel) -> &mut Portal {
        match panel {
            Panel::Record => &mut self.record,
            Panel::Stream => &mut self.stream,
        }
    }
}

const PANELS: [Panel; 2] = [Panel::Record, Panel::Stream];

/// The panel's name in the log.
fn who(panel: Panel) -> &'static str {
    match panel {
        Panel::Record => "record panel",
        Panel::Stream => "stream panel",
    }
}

/// The consumer whose source the panel chooses.
fn consumer(panel: Panel) -> Consumer {
    match panel {
        Panel::Record => Consumer::Recording,
        Panel::Stream => Consumer::Live,
    }
}

impl App {
    pub(super) fn cast_ui(&mut self, panel: Panel, ui: CastUi) {
        // The Record panel locks while recording (FR-004); the Stream panel never locks (FR-006).
        let free = match panel {
            Panel::Record => self.recordings.machine.is_idle(),
            Panel::Stream => true,
        };
        if !free {
            return;
        }
        match ui {
            CastUi::Choose => {
                if self.portals.get(panel).asking.is_none() {
                    self.ask_cast(panel, None, true);
                }
            }
            CastUi::Picked => {
                if self.portals.get(panel).card.is_some() {
                    self.cast_chosen(panel);
                    self.show_cast_card(panel);
                }
            }
        }
    }

    /// The panel's portal source becomes its source: saved as `source = "screen"`, a window picked
    /// in this run forgotten; the Devices tab follows.
    fn cast_chosen(&mut self, panel: Panel) {
        match panel {
            Panel::Record => {
                self.drop_record_window();
                self.store
                    .update(|s| s.recording.source = settings::RecordSource::Screen);
                self.show_record_devices();
            }
            Panel::Stream => {
                self.drop_live_window();
                self.store.update(|s| s.live.source = settings::RecordSource::Screen);
                self.show_stream_devices();
            }
        }
    }

    /// Whether the panel's tab shows: the panel open on Source, on Screen or window, the desktop
    /// with a picker.
    fn cast_tab_shown(&self, panel: Panel) -> bool {
        match panel {
            Panel::Record => {
                let record = Record::get(&self.ui.app);
                record.get_cast_tab()
                    && record.get_cast_available()
                    && self.ui.app.get_record_open()
                    && record.get_category() == RecordCategory::Source
                    && record.get_source_tab() == panel_common::CAST_TAB
            }
            Panel::Stream => {
                let stream = Stream::get(&self.ui.app);
                stream.get_cast_tab()
                    && stream.get_cast_available()
                    && self.ui.app.get_stream_open()
                    && stream.get_category() == StreamCategory::Source
                    && stream.get_source_tab() == panel_common::CAST_TAB
            }
        }
    }

    /// A panel's view changed: a tab starting to show restores its saved source once per run (when
    /// its consumer holds no cast of its own); stopping to show closes the picker, the stream and
    /// the image's session.
    pub(super) fn cast_view_changed(&mut self) {
        for panel in PANELS {
            let shown = self.cast_tab_shown(panel);
            if shown == self.portals.get(panel).shown {
                continue;
            }
            self.portals.get_mut(panel).shown = shown;
            if shown {
                let settings = self.store.get();
                let token = match panel {
                    Panel::Record => settings.recording.portal_token.clone(),
                    Panel::Stream => settings.live.portal_token.clone(),
                };
                let portal = self.portals.get(panel);
                let free =
                    portal.open.is_none() && portal.asking.is_none() && self.screen_kind(consumer(panel)).is_none();
                if free && portal.card.is_none() && !token.is_empty() && !portal.restored {
                    self.portals.get_mut(panel).restored = true;
                    log::info!("{}: restoring the saved screen sharing for its card", who(panel));
                    self.ask_cast(panel, Some(token), false);
                }
            } else {
                self.close_panel_cast(panel);
            }
        }
    }

    /// Opens the portal: the picker (`token` None), or a restore by the saved token.
    fn ask_cast(&mut self, panel: Panel, token: Option<String>, picker: bool) {
        let serial = self.sources.next_number();
        let proxy = self.proxy.clone();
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
        self.portals.get_mut(panel).asking = Some(Asking { serial, cast, picker });
        self.show_casting(panel);
    }

    fn close_panel_cast(&mut self, panel: Panel) {
        let portal = self.portals.get_mut(panel);
        if let Some(asking) = portal.asking.take() {
            let mut cast = asking.cast;
            cast.close();
        }
        if let Some(shot) = portal.shot.take() {
            shot.close();
        }
        if let Some(open) = portal.open.take() {
            log::info!("{}: portal session {} closed", who(panel), open.serial);
            open.close();
        }
        self.show_casting(panel);
    }

    /// The panel whose tab holds the portal session `serial`, if any (else it is the recording's
    /// or the live's).
    fn cast_panel(&self, serial: u64) -> Option<Panel> {
        PANELS.into_iter().find(|&panel| {
            let portal = self.portals.get(panel);
            portal.asking.as_ref().is_some_and(|a| a.serial == serial)
                || portal.open.as_ref().is_some_and(|o| o.serial == serial)
        })
    }

    /// Whether the portal session `serial` is a panel's.
    pub(super) fn panel_cast(&self, serial: u64) -> bool {
        self.cast_panel(serial).is_some()
    }

    /// An event of a panel's portal session `serial`.
    pub(super) fn panel_cast_event(&mut self, serial: u64, event: CastEvent) {
        let Some(panel) = self.cast_panel(serial) else {
            return;
        };
        if self
            .portals
            .get(panel)
            .asking
            .as_ref()
            .is_some_and(|a| a.serial == serial)
        {
            self.answered(panel, event);
            return;
        }
        match event {
            CastEvent::Closed => {
                // The shared window closed, or the system's indicator stopped the sharing.
                log::info!("{}: portal session {serial} closed by the system", who(panel));
                let portal = self.portals.get_mut(panel);
                if let Some(shot) = portal.shot.take() {
                    shot.close();
                }
                if let Some(open) = portal.open.take() {
                    open.close();
                }
                portal.card = None;
                self.show_cast_card(panel);
            }
            other => log::debug!("{}: portal session {serial}: {other:?}", who(panel)),
        }
    }

    /// The picker was answered, or the restore came back.
    fn answered(&mut self, panel: Panel, event: CastEvent) {
        let Some(asking) = self.portals.get_mut(panel).asking.take() else {
            return;
        };
        match event {
            CastEvent::Started { cast, token } => {
                log::info!(
                    "{}: portal session {} shares {:?} node {} ({}x{})",
                    who(panel),
                    asking.serial,
                    cast.kind,
                    cast.node,
                    cast.width,
                    cast.height
                );
                let portal = self.portals.get_mut(panel);
                if let Some(shot) = portal.shot.take() {
                    shot.close();
                }
                if let Some(open) = portal.open.take() {
                    open.close();
                }
                if let Some(token) = token {
                    self.store.update(|s| match panel {
                        Panel::Record => s.recording.portal_token = token,
                        Panel::Stream => s.live.portal_token = token,
                    });
                }
                let portal = self.portals.get_mut(panel);
                portal.card = Some(Card {
                    kind: cast.kind,
                    name: cast.name.clone(),
                    size: (cast.width > 0 && cast.height > 0).then_some((cast.width, cast.height)),
                    image: slint::Image::default(),
                });
                portal.open = Some(OpenCast {
                    serial: asking.serial,
                    cast: asking.cast,
                    stream: cast,
                });
                if asking.picker {
                    self.cast_chosen(panel);
                } else {
                    self.show_devices(panel);
                }
                self.take_cast_image(panel);
            }
            CastEvent::Cancelled | CastEvent::Closed => {
                log::info!("{}: the picker was closed; the source stays as it was", who(panel));
                let mut cast = asking.cast;
                cast.close();
            }
            CastEvent::Unavailable => {
                log::warn!("{}: no screen sharing portal", who(panel));
                let mut cast = asking.cast;
                cast.close();
                match panel {
                    Panel::Record => Record::get(&self.ui.app).set_cast_available(false),
                    Panel::Stream => Stream::get(&self.ui.app).set_cast_available(false),
                }
            }
            CastEvent::Failed(text) => {
                log::warn!("{}: the portal failed: {text}", who(panel));
                let mut cast = asking.cast;
                cast.close();
            }
        }
        self.show_cast_card(panel);
        self.show_casting(panel);
    }

    /// The panel's Devices tab (and its Quality's source) shown again.
    fn show_devices(&mut self, panel: Panel) {
        match panel {
            Panel::Record => self.show_record_devices(),
            Panel::Stream => self.show_stream_devices(),
        }
    }

    /// Opens the session that takes the card's image from the open stream, at the image box's
    /// pixels; its first frame becomes the image.
    fn take_cast_image(&mut self, panel: Panel) {
        let Some(open) = &self.portals.get(panel).open else {
            return;
        };
        let source = ScreenSource::Portal {
            fd: open.stream.raw_fd(),
            node: open.stream.node,
        };
        let (width, height) = panel_common::cast_image_size(CAST_IMAGE, self.ui.app.window().scale_factor());
        let number = self.sources.next_number();
        let events = self.proxy.clone();
        let session = ScreenSession::open(source, width, height, recording::FALLBACK_FPS, number, move |event| {
            let _ = events.send_event(UserEvent::Screen { number, event });
        });
        let taken = Arc::new(AtomicBool::new(false));
        let proxy = self.proxy.clone();
        let tap = session.tap(1, move |buffer, _| {
            if taken.swap(true, Ordering::SeqCst) {
                return;
            }
            let still = capture::screen::still_of(&buffer, width, height);
            let _ = proxy.send_event(UserEvent::CastImage { number, still });
        });
        self.portals.get_mut(panel).shot = Some(Shot {
            number,
            session,
            _tap: tap,
        });
    }

    /// The panel whose card image screen session `number` takes, if any.
    fn shot_panel(&self, number: u64) -> Option<Panel> {
        PANELS.into_iter().find(|&panel| {
            self.portals
                .get(panel)
                .shot
                .as_ref()
                .is_some_and(|shot| shot.number == number)
        })
    }

    /// Whether screen session `number` is a card image's.
    pub(super) fn cast_shot(&self, number: u64) -> bool {
        self.shot_panel(number).is_some()
    }

    /// An event of a card image's session `number`: its size; an error closes it (the card keeps
    /// no image).
    pub(super) fn cast_shot_event(&mut self, number: u64, event: ScreenEvent) {
        let Some(panel) = self.shot_panel(number) else {
            return;
        };
        match event {
            ScreenEvent::Playing { width, height, .. } => {
                if let Some(card) = &mut self.portals.get_mut(panel).card
                    && width > 0
                    && height > 0
                {
                    card.size = Some((width, height));
                    self.show_cast_card(panel);
                    // Quality's Native items follow the size now known (direct link T048).
                    self.show_devices(panel);
                }
            }
            ScreenEvent::Lost | ScreenEvent::Error(_) => {
                log::warn!("{}: the card's image was not taken: {event:?}", who(panel));
                if let Some(shot) = self.portals.get_mut(panel).shot.take() {
                    shot.close();
                }
            }
        }
    }

    /// A card image's first frame: shown with round corners; its session closes (the stream stays
    /// open).
    pub(super) fn cast_image(&mut self, number: u64, still: Option<capture::Still>) {
        let Some(panel) = self.shot_panel(number) else {
            return;
        };
        let portal = self.portals.get_mut(panel);
        if let Some(shot) = portal.shot.take() {
            shot.close();
        }
        let (Some(still), Some(card)) = (still, &mut portal.card) else {
            log::warn!("{}: the card's first frame could not be read", who(panel));
            return;
        };
        let mut rgba = Rgba {
            width: still.width,
            height: still.height,
            pixels: still.rgba(),
        };
        let radius = panel_common::image_radius(rgba.width, rgba.height, CAST_IMAGE, IMAGE_RADIUS);
        panel_common::round_corners(&mut rgba, radius);
        card.image = super::source_cards::image(&rgba);
        self.show_cast_card(panel);
    }

    /// Whether the panel's tab holds an open stream to take.
    pub(super) fn panel_cast_open(&self, panel: Panel) -> bool {
        self.portals.get(panel).open.is_some()
    }

    /// Start or Go live takes the panel's stream: no second portal session, no picker.
    pub(super) fn take_panel_cast(&mut self, panel: Panel) -> Option<OpenCast> {
        let portal = self.portals.get_mut(panel);
        if let Some(shot) = portal.shot.take() {
            shot.close();
        }
        let open = portal.open.take()?;
        log::info!("{}: takes the panel's portal session {}", who(panel), open.serial);
        Some(open)
    }

    /// A recording or live ended with its portal session alive: the panel's tab keeps it while it
    /// shows (with a card for it), else it closes.
    pub(super) fn give_back_cast(&mut self, panel: Panel, open: OpenCast) {
        let portal = self.portals.get(panel);
        if !portal.shown || portal.open.is_some() || portal.asking.is_some() {
            open.close();
            return;
        }
        log::info!("{}: keeps portal session {}", who(panel), open.serial);
        let portal = self.portals.get_mut(panel);
        let fresh = portal.card.is_none();
        if fresh {
            portal.card = Some(Card {
                kind: open.stream.kind,
                name: open.stream.name.clone(),
                size: (open.stream.width > 0 && open.stream.height > 0)
                    .then_some((open.stream.width, open.stream.height)),
                image: slint::Image::default(),
            });
        }
        portal.open = Some(open);
        if fresh {
            self.take_cast_image(panel);
        }
        self.show_cast_card(panel);
    }

    /// Linux, Start with the portal's source and nothing to restore: the Record panel on the tab,
    /// where Choose asks (FR-035: the Record hotkey shows the panel instead of starting).
    pub(super) fn show_cast_tab(&mut self) {
        let record = Record::get(&self.ui.app);
        record.set_category(RecordCategory::Source);
        record.set_source_tab(panel_common::CAST_TAB);
        self.store
            .update(|s| s.recording.category = settings::RecordCategory::Source);
        if !self.ui.app.get_record_open() {
            self.ui.app.set_record_open(true);
            self.recordings.show_window = true;
        }
        self.cast_view_changed();
        self.request_redraw();
    }

    /// The same for the live's key and popover (direct link FR-032): the Stream panel on the tab.
    pub(super) fn show_live_cast_tab(&mut self) {
        let stream = Stream::get(&self.ui.app);
        stream.set_category(StreamCategory::Source);
        stream.set_source_tab(panel_common::CAST_TAB);
        self.store.update(|s| s.live.category = settings::LiveCategory::Source);
        self.ui.app.set_stream_open(true);
        self.lives.show_window = true;
        self.cast_view_changed();
        self.request_redraw();
    }

    /// The portal source the panel's card shows: its shown name and its own size (0 × 0 when not
    /// known), for the Quality category (recording FR-023, direct link FR-010).
    pub(super) fn portal_source(&self, panel: Panel) -> Option<(ShownName, (u32, u32))> {
        let card = self.portals.get(panel).card.as_ref()?;
        Some((recording::cast_name(card.kind, &card.name), card.size.unwrap_or((0, 0))))
    }

    /// The panel's card from the kept state and the settings.
    pub(super) fn show_cast_card(&mut self, panel: Panel) {
        let settings = self.store.get();
        let chosen = match panel {
            Panel::Record => settings.recording.source == settings::RecordSource::Screen,
            Panel::Stream => settings.live.source == settings::RecordSource::Screen,
        };
        let model = match &self.portals.get(panel).card {
            Some(card) => {
                let name = match recording::cast_name(card.kind, &card.name) {
                    ShownName::Given(name) => name,
                    _ => String::new(),
                };
                RecordCast {
                    shown: true,
                    image: card.image.clone(),
                    name: name.into(),
                    window: card.kind == CastKind::Window,
                    size: card.size.map(|(w, h)| format!("{w} × {h}")).unwrap_or_default().into(),
                    chosen,
                }
            }
            None => RecordCast::default(),
        };
        match panel {
            Panel::Record => Record::get(&self.ui.app).set_cast(model),
            Panel::Stream => Stream::get(&self.ui.app).set_cast(model),
        }
        self.request_redraw();
    }

    fn show_casting(&self, panel: Panel) {
        let asking = self.portals.get(panel).asking.is_some();
        match panel {
            Panel::Record => Record::get(&self.ui.app).set_casting(asking),
            Panel::Stream => Stream::get(&self.ui.app).set_casting(asking),
        }
    }

    /// Closes both tabs' portal sessions at quit.
    pub(super) fn drop_panel_cast(&mut self) {
        for panel in PANELS {
            self.close_panel_cast(panel);
        }
    }
}

/// Sets both tabs' starting state (FR-006, FR-010, FR-014; direct link FR-007): whether they
/// exist, whether the desktop has a picker, the tab each panel opens on.
pub(super) fn init(record: &Record<'_>, stream: &Stream<'_>, settings: &settings::Settings) {
    let tab = !platform::IS_WINDOWS;
    record.set_cast_tab(tab);
    stream.set_cast_tab(tab);
    if tab {
        let available = ScreenCast::available();
        record.set_cast_available(available);
        stream.set_cast_available(available);
        record.set_source_tab(panel_common::initial_cast_tab(&settings.recording, available));
        stream.set_source_tab(panel_common::initial_cast_tab(&settings.live, available));
    }
}
