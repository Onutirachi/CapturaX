//! The Record panel's Linux **Screen or window** tab (recording T042, FR-006, FR-010, FR-014;
//! research R9). **Choose** (or **Change**) opens the system's picker at once; a choice shows as a
//! card with the first frame of its stream, its name or kind and **Change**, and becomes the
//! recording's source; cancelling keeps the previous one. The token the portal returns is saved at
//! every `Started`. The portal session (the "stream") stays open while the tab shows the card and
//! Start takes it over ([`App::take_panel_cast`]); a recording that ends hands it back while the tab
//! shows ([`App::give_back_cast`]); it closes when the tab stops showing and nothing records.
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
use crate::record_panel;
use crate::recording::{self, ShownName};
use crate::ui::{Record, RecordCast, RecordCategory};

/// The card's image box width, logical pixels (record-panel.slint `Cards.cast-image`).
const CAST_IMAGE: f32 = 220.0;
/// The image box's corner radius, logical pixels.
const IMAGE_RADIUS: f32 = 8.0;

/// What the tab asks.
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

/// The tab's state on the main thread.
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

impl App {
    pub(super) fn cast_ui(&mut self, ui: CastUi) {
        match ui {
            CastUi::Choose => {
                if self.recordings.machine.is_idle() && self.portal.asking.is_none() {
                    self.ask_cast(None, true);
                }
            }
            CastUi::Picked => {
                if self.recordings.machine.is_idle() && self.portal.card.is_some() {
                    self.drop_record_window();
                    self.store
                        .update(|s| s.recording.source = settings::RecordSource::Screen);
                    self.show_cast_card();
                    self.show_record_devices();
                }
            }
        }
    }

    /// The panel's view changed: the tab starting to show restores the saved source once per run
    /// (when idle: a recording holds its own); stopping to show closes the picker, the stream and
    /// the image's session.
    pub(super) fn cast_view_changed(&mut self) {
        let record = Record::get(&self.ui.app);
        let shown = record.get_cast_tab()
            && record.get_cast_available()
            && self.ui.app.get_record_open()
            && record.get_category() == RecordCategory::Source
            && record.get_source_tab() == record_panel::CAST_TAB;
        if shown == self.portal.shown {
            return;
        }
        self.portal.shown = shown;
        if shown {
            let token = self.store.get().recording.portal_token.clone();
            let free = self.portal.open.is_none()
                && self.portal.asking.is_none()
                && self.screen_kind(crate::screens::Consumer::Recording).is_none();
            if free && self.portal.card.is_none() && !token.is_empty() && !self.portal.restored {
                self.portal.restored = true;
                log::info!("record panel: restoring the saved screen sharing for its card");
                self.ask_cast(Some(token), false);
            }
        } else {
            self.close_panel_cast();
        }
    }

    /// Opens the portal: the picker (`token` None), or a restore by the saved token.
    fn ask_cast(&mut self, token: Option<String>, picker: bool) {
        let serial = self.sources.next_number();
        let proxy = self.proxy.clone();
        let cast = ScreenCast::start(token, move |event| {
            let _ = proxy.send_event(UserEvent::Cast {
                serial,
                event: Handed::new(event),
            });
        });
        log::info!(
            "record panel: portal session {serial} {}",
            if picker {
                "shows the picker"
            } else {
                "restores the saved source"
            }
        );
        self.portal.asking = Some(Asking { serial, cast, picker });
        self.show_casting();
    }

    fn close_panel_cast(&mut self) {
        if let Some(asking) = self.portal.asking.take() {
            let mut cast = asking.cast;
            cast.close();
        }
        if let Some(shot) = self.portal.shot.take() {
            shot.close();
        }
        if let Some(open) = self.portal.open.take() {
            log::info!("record panel: portal session {} closed", open.serial);
            open.close();
        }
        self.show_casting();
    }

    /// Whether the portal session `serial` is the tab's (else it is the recording's).
    pub(super) fn panel_cast(&self, serial: u64) -> bool {
        self.portal.asking.as_ref().is_some_and(|a| a.serial == serial)
            || self.portal.open.as_ref().is_some_and(|o| o.serial == serial)
    }

    /// An event of the tab's portal session `serial`.
    pub(super) fn panel_cast_event(&mut self, serial: u64, event: CastEvent) {
        if self.portal.asking.as_ref().is_some_and(|a| a.serial == serial) {
            self.answered(event);
            return;
        }
        match event {
            CastEvent::Closed => {
                // The shared window closed, or the system's indicator stopped the sharing.
                log::info!("record panel: portal session {serial} closed by the system");
                if let Some(shot) = self.portal.shot.take() {
                    shot.close();
                }
                if let Some(open) = self.portal.open.take() {
                    open.close();
                }
                self.portal.card = None;
                self.show_cast_card();
            }
            other => log::debug!("record panel: portal session {serial}: {other:?}"),
        }
    }

    /// The picker was answered, or the restore came back.
    fn answered(&mut self, event: CastEvent) {
        let Some(asking) = self.portal.asking.take() else {
            return;
        };
        match event {
            CastEvent::Started { cast, token } => {
                log::info!(
                    "record panel: portal session {} shares {:?} node {} ({}x{})",
                    asking.serial,
                    cast.kind,
                    cast.node,
                    cast.width,
                    cast.height
                );
                if let Some(shot) = self.portal.shot.take() {
                    shot.close();
                }
                if let Some(open) = self.portal.open.take() {
                    open.close();
                }
                let picker = asking.picker;
                self.store.update(|s| {
                    if let Some(token) = token {
                        s.recording.portal_token = token;
                    }
                    if picker {
                        s.recording.source = settings::RecordSource::Screen;
                    }
                });
                if picker {
                    self.drop_record_window();
                }
                self.portal.card = Some(Card {
                    kind: cast.kind,
                    name: cast.name.clone(),
                    size: (cast.width > 0 && cast.height > 0).then_some((cast.width, cast.height)),
                    image: slint::Image::default(),
                });
                self.portal.open = Some(OpenCast {
                    serial: asking.serial,
                    cast: asking.cast,
                    stream: cast,
                });
                self.take_cast_image();
                self.show_record_devices();
            }
            CastEvent::Cancelled | CastEvent::Closed => {
                log::info!("record panel: the picker was closed; the source stays as it was");
                let mut cast = asking.cast;
                cast.close();
            }
            CastEvent::Unavailable => {
                log::warn!("record panel: no screen sharing portal");
                let mut cast = asking.cast;
                cast.close();
                Record::get(&self.ui.app).set_cast_available(false);
            }
            CastEvent::Failed(text) => {
                log::warn!("record panel: the portal failed: {text}");
                let mut cast = asking.cast;
                cast.close();
            }
        }
        self.show_cast_card();
        self.show_casting();
    }

    /// Opens the session that takes the card's image from the open stream, at the image box's
    /// pixels; its first frame becomes the image.
    fn take_cast_image(&mut self) {
        let Some(open) = &self.portal.open else {
            return;
        };
        let source = ScreenSource::Portal {
            fd: open.stream.raw_fd(),
            node: open.stream.node,
        };
        let (width, height) = record_panel::cast_image_size(CAST_IMAGE, self.ui.app.window().scale_factor());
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
        self.portal.shot = Some(Shot {
            number,
            session,
            _tap: tap,
        });
    }

    /// Whether screen session `number` is the card image's.
    pub(super) fn cast_shot(&self, number: u64) -> bool {
        self.portal.shot.as_ref().is_some_and(|shot| shot.number == number)
    }

    /// An event of the card image's session: its size; an error closes it (the card keeps no
    /// image).
    pub(super) fn cast_shot_event(&mut self, event: ScreenEvent) {
        match event {
            ScreenEvent::Playing { width, height, .. } => {
                if let Some(card) = &mut self.portal.card
                    && width > 0
                    && height > 0
                {
                    card.size = Some((width, height));
                    self.show_cast_card();
                }
            }
            ScreenEvent::Lost | ScreenEvent::Error(_) => {
                log::warn!("record panel: the card's image was not taken: {event:?}");
                if let Some(shot) = self.portal.shot.take() {
                    shot.close();
                }
            }
        }
    }

    /// The card image's first frame: shown with round corners; its session closes (the stream
    /// stays open).
    pub(super) fn cast_image(&mut self, number: u64, still: Option<capture::Still>) {
        if !self.cast_shot(number) {
            return;
        }
        if let Some(shot) = self.portal.shot.take() {
            shot.close();
        }
        let (Some(still), Some(card)) = (still, &mut self.portal.card) else {
            log::warn!("record panel: the card's first frame could not be read");
            return;
        };
        let mut rgba = Rgba {
            width: still.width,
            height: still.height,
            pixels: still.rgba(),
        };
        let radius = record_panel::image_radius(rgba.width, rgba.height, CAST_IMAGE, IMAGE_RADIUS);
        record_panel::round_corners(&mut rgba, radius);
        card.image = super::record_cards::image(&rgba);
        self.show_cast_card();
    }

    /// Start takes the tab's stream: no second portal session, no picker.
    pub(super) fn take_panel_cast(&mut self) -> Option<OpenCast> {
        if let Some(shot) = self.portal.shot.take() {
            shot.close();
        }
        let open = self.portal.open.take()?;
        log::info!("recording: takes the panel's portal session {}", open.serial);
        Some(open)
    }

    /// A recording ended with its portal session alive: the tab keeps it while it shows (with a
    /// card for it), else it closes.
    pub(super) fn give_back_cast(&mut self, open: OpenCast) {
        if !self.portal.shown || self.portal.open.is_some() || self.portal.asking.is_some() {
            open.close();
            return;
        }
        log::info!("record panel: keeps portal session {}", open.serial);
        let fresh = self.portal.card.is_none();
        if fresh {
            self.portal.card = Some(Card {
                kind: open.stream.kind,
                name: open.stream.name.clone(),
                size: (open.stream.width > 0 && open.stream.height > 0)
                    .then_some((open.stream.width, open.stream.height)),
                image: slint::Image::default(),
            });
        }
        self.portal.open = Some(open);
        if fresh {
            self.take_cast_image();
        }
        self.show_cast_card();
    }

    /// Linux, Start with the portal's source and nothing to restore: the panel on the tab, where
    /// Choose asks (FR-035: the Record hotkey shows the panel instead of starting).
    pub(super) fn show_cast_tab(&mut self) {
        let record = Record::get(&self.ui.app);
        record.set_category(RecordCategory::Source);
        record.set_source_tab(record_panel::CAST_TAB);
        self.store
            .update(|s| s.recording.category = settings::RecordCategory::Source);
        if !self.ui.app.get_record_open() {
            self.ui.app.set_record_open(true);
            self.recordings.show_window = true;
        }
        self.cast_view_changed();
        self.request_redraw();
    }

    /// The portal source the tab's card shows: its shown name and its own size (0 × 0 when not
    /// known), for the Quality category (FR-023).
    pub(super) fn portal_source(&self) -> Option<(crate::recording::ShownName, (u32, u32))> {
        let card = self.portal.card.as_ref()?;
        Some((
            crate::recording::cast_name(card.kind, &card.name),
            card.size.unwrap_or((0, 0)),
        ))
    }

    /// The card from the kept state and the settings.
    pub(super) fn show_cast_card(&mut self) {
        let settings = self.store.get();
        let chosen = settings.recording.source == settings::RecordSource::Screen;
        let model = match &self.portal.card {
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
        Record::get(&self.ui.app).set_cast(model);
        self.request_redraw();
    }

    fn show_casting(&self) {
        Record::get(&self.ui.app).set_casting(self.portal.asking.is_some());
    }

    /// Closes the tab's portal sessions at quit.
    pub(super) fn drop_panel_cast(&mut self) {
        self.close_panel_cast();
    }
}

/// Sets the tab's starting state (FR-006, FR-010, FR-014): whether it exists, whether the desktop
/// has a picker, the tab the panel opens on.
pub(super) fn init(record: &Record<'_>, settings: &settings::Settings) {
    let tab = !platform::IS_WINDOWS;
    record.set_cast_tab(tab);
    if tab {
        let available = ScreenCast::available();
        record.set_cast_available(available);
        record.set_source_tab(record_panel::initial_cast_tab(settings, available));
    }
}
