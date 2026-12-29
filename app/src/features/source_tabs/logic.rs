//! The Record and Stream panels' source tabs (recording T041, T042; direct link T047; code
//! structure T032).
//!
//! **Screens** and **Windows** (Windows; recording FR-006, FR-008, FR-009, FR-011a; direct link
//! FR-007): the lists are read on a worker while a card tab shows (windows every 2 s, screens every
//! 3 s), the cards keeping their places; the shown tab's items get preview images, nothing is
//! captured while no card tab shows. Only one panel is open at a time, so one list and one set of
//! images serve both; each panel's cards mark its own choice.
//!
//! **Screen or window** (Linux; recording FR-006, FR-010, FR-014, research R9; direct link FR-007),
//! one state per panel: the portal cannot tell that two picks are the same screen, so each panel
//! keeps its own cast (direct link FR-008, research R12). **Choose** (or **Change**) opens the
//! system's picker at once; a choice shows as a card with the first frame of its stream, its name
//! or kind and **Change**, and becomes the panel's source; cancelling keeps the previous one. The
//! token the portal returns is saved at every `Started`. The portal session (the "stream") stays
//! open while the tab shows the card and Start or Go live takes it over ([`Event::Lend`]); a
//! recording or live that ends hands it back while the tab shows ([`Event::HandedBack`]); it
//! closes when the tab stops showing and nothing uses it. With a token saved, the first time the
//! tab shows in a run restores that source to show its card (maintainer, 2026-12-04): a valid
//! token skips the picker; a stale one shows it, and cancelling it leaves the tab on **Choose**.
//!
//! A pick reaches the recording or the live as [`Note::SourcePicked`]: it saves it and keeps the
//! window picked in this run, which the cards read from its facts.

use std::time::{Duration, Instant};

use capture::{ScreenEvent, Still};
use platform::capture::Rgba;
use platform::capture::Screen;
use platform::capture::Thumbnail;
use platform::capture::Window;

use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};
use crate::features::recording::logic::ShownName;
use crate::features::screen_source::logic::CastNews;
use crate::panels::Panel;
use crate::panels::cards::{self, ScreenCard, SourceTab, WindowCard};
use crate::services::screens::Consumer;

/// How often the shown tab's list is read again (FR-009).
pub const WINDOWS_EVERY: Duration = Duration::from_secs(2);
pub const SCREENS_EVERY: Duration = Duration::from_secs(3);

/// The panels, in the order an event reaches them.
const PANELS: [Panel; 2] = [Panel::Record, Panel::Stream];

/// What the panels' Source categories show, read from the interface as it changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct View {
    /// The card tab that shows (Windows), with its panel: open on Source, Screens or Windows chosen.
    pub cards: Option<(Panel, SourceTab)>,
    /// The Record panel's Screen or window tab shows (Linux, the desktop with a picker).
    pub record_cast: bool,
    /// The Stream panel's.
    pub stream_cast: bool,
    /// The Record panel is open.
    pub record_open: bool,
    /// The Stream panel is open.
    pub stream_open: bool,
}

impl View {
    fn cast(&self, panel: Panel) -> bool {
        match panel {
            Panel::Record => self.record_cast,
            Panel::Stream => self.stream_cast,
        }
    }
}

/// What a panel's tab picked, for the recording or the live to make the panel's source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// A screen by its path: saved.
    Screen(String),
    /// A window by its handle, with its app's key (the Audio list becomes that app alone).
    Window { handle: u64, app: String },
    /// The portal source the card shows: saved as `source = "screen"`.
    Cast,
}

/// A portal stream: its shown name, whether it is a window, its size (0 × 0 when not given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub name: ShownName,
    pub window: bool,
    pub size: (u32, u32),
}

/// One panel's cards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelCards {
    pub screens: Vec<ScreenCard>,
    pub windows: Vec<WindowCard>,
}

/// Both panels' Screens and Windows cards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cards {
    pub record: PanelCards,
    pub stream: PanelCards,
}

/// The Linux card: its name (empty when the portal gave none; the kind shows), whether it is a
/// window, its size once known, whether it is the panel's source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastCard {
    pub name: String,
    pub window: bool,
    pub size: Option<(u32, u32)>,
    pub chosen: bool,
}

/// What a panel's tab knows of its portal source, published for the Quality category and Go live.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelCast {
    /// The card's shown name and the source's own size (0 × 0 when not known).
    pub source: Option<(ShownName, (u32, u32))>,
    /// The tab holds an open stream to take.
    pub open: bool,
}

/// Both panels' portal sources: what the source tabs publish (read by both panels' Quality and the
/// live).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Casts {
    pub record: PanelCast,
    pub stream: PanelCast,
}

impl Casts {
    pub fn get(&self, panel: Panel) -> &PanelCast {
        match panel {
            Panel::Record => &self.record,
            Panel::Stream => &self.stream,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A panel opened or closed, or another category or tab shows: the executor reads the view.
    ViewChanged,
    /// The executor's answer: what the panels show.
    Viewed(View),
    /// The cards show again: a choice changed.
    Show,
    /// A Screens card was clicked, by its index in the cards last shown (taken while the panel is
    /// free: the Record panel locks while recording, FR-004; the Stream panel never locks, a live
    /// keeps its source until Apply, direct link FR-006).
    PickScreen(Panel, usize),
    /// A Windows card was clicked.
    PickWindow(Panel, usize),
    /// The screens, read on the worker.
    Screens(Vec<Screen>),
    /// The windows, read on the worker.
    Windows(Vec<Window>),
    /// The list's worker did not start.
    ListFailed,
    /// A preview image taken.
    Image(Thumbnail, Rgba),
    /// **Choose** or **Change** (taken while the panel is free).
    Choose(Panel),
    /// A click on the Linux card (taken while the panel is free).
    CastPicked(Panel),
    /// An event of the panel's portal session: the picker's or the restore's answer (`asked`), else
    /// of its open stream (routed by its serial through the executor).
    Cast {
        panel: Panel,
        asked: bool,
        news: CastNews,
    },
    /// An event of the session taking the card's image (the executor drops a closed one's).
    Shot {
        panel: Panel,
        number: u64,
        event: ScreenEvent,
    },
    /// The first frame of the session taking the card's image, None when it could not be read.
    ShotFrame {
        panel: Panel,
        number: u64,
        still: Option<Still>,
    },
    /// Start or Go live holds the panel's portal source: the tab lends its stream, when it holds
    /// one, through the cast service (no second portal session, no picker); the card's image
    /// session closes.
    Lend(Panel),
    /// Another pick replaced the cast a live let go of: the portal session it left in the cast
    /// service closes, not handed back.
    Discard(Panel),
    /// A recording or live let its source go: a portal session still alive in the cast service
    /// comes back to the panel's tab.
    Return(Panel),
    /// The executor took back a recording's or live's portal session still alive (its answer to
    /// [`Command::TakeBack`]).
    HandedBack(Panel, Stream),
    Tick,
    /// Linux, Start or Go live with the portal's source and nothing to restore
    /// ([`Note::CastTabAsked`]): the panel shows its Screen or window tab, where Choose asks.
    CastTab(Panel),
    /// The executor showed the panel on that tab: what shows now, and whether the window is asked
    /// to show (the panel opened, or the Stream panel's).
    CastTabShown {
        view: View,
        window: bool,
    },
    /// The app quits: the panels' portal sessions close.
    Exiting,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Reads what the panels show, answered [`Event::Viewed`].
    ReadView,
    /// Reads the tab's list on a worker.
    List(SourceTab),
    /// The items whose preview images are taken; nothing while no card tab shows.
    Thumbnails(Vec<Thumbnail>),
    /// Keeps the images of these listed items only.
    Prune(Vec<Thumbnail>),
    /// The listed windows' icons, by handle (None: the window has none).
    Icons(Vec<(u64, Option<Rgba>)>),
    /// Keeps a preview image, its corners rounded as the panel's image box shows them.
    KeepImage { item: Thumbnail, rgba: Rgba, panel: Panel },
    /// Shows both panels' Screens and Windows cards.
    ShowCards(Cards),
    /// Opens the portal: the picker (`token` None, or a stale one), or a restore by the token.
    Ask {
        panel: Panel,
        token: Option<String>,
        picker: bool,
    },
    /// Closes the picker's portal session (cancelled, unavailable, failed).
    CloseAsking(Panel),
    /// The answered portal session becomes the panel's open stream; the image's session and the
    /// stream before close.
    Opened(Panel),
    /// The desktop has no ScreenCast portal (FR-010): the panel's tab says so.
    Unavailable(Panel),
    /// The system closed the open stream: it closes with the image's session.
    CloseOpen(Panel),
    /// Closes the picker, the image's session and the stream (the tab stops showing, the quit).
    Close(Panel),
    /// Opens the session that takes the card's image from the open stream.
    TakeImage(Panel),
    /// Closes the session taking the card's image.
    CloseShot(Panel),
    /// The card's image from the first frame, its corners rounded.
    KeepCastImage(Panel, Still),
    /// The card has no image.
    ClearCastImage(Panel),
    /// Lends the panel's open stream to the screen source through the cast service; the card's
    /// image session closes.
    Lend(Panel),
    /// Closes the portal session the cast service keeps for the panel, if any.
    Discard(Panel),
    /// Takes back the portal session the cast service keeps for the panel, if any: answered by
    /// [`Event::HandedBack`].
    TakeBack(Panel),
    /// The stream handed back becomes the panel's open stream.
    KeepHandedBack(Panel),
    /// The stream handed back closes.
    CloseHandedBack(Panel),
    /// Shows the panel's Linux card (None: no card).
    ShowCast(Panel, Option<CastCard>),
    /// Shows whether the panel's picker is open.
    ShowCasting(Panel, bool),
    /// Shows the panel, on its Source category's Screen or window tab: answered by
    /// [`Event::CastTabShown`].
    ShowCastTab(Panel),
}

/// The portal tokens the tabs save, and the Source category the cast tab shows in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Token(Panel, String),
    SourceCategory(Panel),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut settings::Settings) {
        match self {
            Edit::Token(Panel::Record, token) => settings.recording.portal_token.clone_from(token),
            Edit::Token(Panel::Stream, token) => settings.live.portal_token.clone_from(token),
            Edit::SourceCategory(Panel::Record) => settings.recording.category = settings::RecordCategory::Source,
            Edit::SourceCategory(Panel::Stream) => settings.live.category = settings::LiveCategory::Source,
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

/// What the portal is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asking {
    /// Choose or Change: the choice becomes the source.
    Picker,
    /// The saved token, to show its card.
    Restore,
}

/// What the card shows, kept for the run.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Card {
    name: ShownName,
    window: bool,
    /// The source's own size, once known (the portal gives none for a window).
    size: Option<(u32, u32)>,
}

impl Card {
    fn of(stream: Stream) -> Self {
        let (width, height) = stream.size;
        Card {
            name: stream.name,
            window: stream.window,
            size: (width > 0 && height > 0).then_some(stream.size),
        }
    }
}

/// One panel's Screen or window tab.
#[derive(Debug, Default)]
struct Portal {
    /// The tab shows.
    shown: bool,
    asking: Option<Asking>,
    /// A portal session with its stream is open (the executor holds it).
    open: bool,
    card: Option<Card>,
    /// The saved token was tried in this run.
    restored: bool,
}

#[derive(Debug, Default)]
pub struct SourceTabs {
    /// The card tab that shows, if any, and its panel.
    shown: Option<(Panel, SourceTab)>,
    /// The lists in the cards' places.
    screens: Vec<Screen>,
    windows: Vec<Window>,
    /// A list is being read on the worker.
    listing: bool,
    /// When the shown tab's list is read again.
    next_list: Option<Instant>,
    /// The items last handed to the preview images' worker.
    items: Vec<Thumbnail>,
    record: Portal,
    stream: Portal,
}

/// The panel's name in the log.
pub(super) fn who(panel: Panel) -> &'static str {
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

/// The tab's list period.
fn every(tab: SourceTab) -> Duration {
    match tab {
        SourceTab::Screens => SCREENS_EVERY,
        SourceTab::Windows | SourceTab::Devices => WINDOWS_EVERY,
    }
}

impl SourceTabs {
    fn portal(&self, panel: Panel) -> &Portal {
        match panel {
            Panel::Record => &self.record,
            Panel::Stream => &self.stream,
        }
    }

    fn portal_mut(&mut self, panel: Panel) -> &mut Portal {
        match panel {
            Panel::Record => &mut self.record,
            Panel::Stream => &mut self.stream,
        }
    }

    /// A panel's view changed: a card tab that starts showing shows the cards it has at once,
    /// reads its list and takes its images; one that stops showing stops both (FR-009). A Screen
    /// or window tab starting to show restores its saved source once per run (when its consumer
    /// holds no cast of its own); stopping to show closes the picker, the stream and the image's
    /// session.
    fn viewed(&mut self, view: View, ctx: &Ctx, outs: &mut Outs) {
        if view.cards != self.shown {
            let tab = view.cards.map(|(_, tab)| tab);
            let was = self.shown.map(|(_, tab)| tab);
            self.shown = view.cards;
            match tab {
                Some(tab) => {
                    self.show(ctx, outs);
                    // Another panel on the same tab keeps the list it has and its schedule.
                    if was != Some(tab) {
                        self.list(tab, ctx.now, outs);
                    }
                }
                None => self.next_list = None,
            }
            self.sync_thumbnails(outs);
        }
        for panel in PANELS {
            let shown = view.cast(panel);
            if shown == self.portal(panel).shown {
                continue;
            }
            self.portal_mut(panel).shown = shown;
            if shown {
                let token = match panel {
                    Panel::Record => &ctx.settings.recording.portal_token,
                    Panel::Stream => &ctx.settings.live.portal_token,
                };
                let held = ctx.facts.screen_source.get(consumer(panel)).is_some();
                let portal = self.portal(panel);
                let free = !portal.open && portal.asking.is_none() && !held;
                if free && portal.card.is_none() && !token.is_empty() && !portal.restored {
                    self.portal_mut(panel).restored = true;
                    log::info!("{}: restoring the saved screen sharing for its card", who(panel));
                    self.ask(panel, Some(token.clone()), Asking::Restore, outs);
                }
            } else {
                self.close(panel, outs);
            }
        }
    }

    /// Reads the tab's list on the worker; the next read is scheduled from now.
    fn list(&mut self, tab: SourceTab, now: Instant, outs: &mut Outs) {
        self.next_list = Some(now + every(tab));
        if self.listing {
            return;
        }
        self.listing = true;
        outs.push(Out::Do(Command::List(tab)));
    }

    /// Hands the shown tab's items to the preview images' worker, empty when no card tab shows
    /// (FR-009).
    fn sync_thumbnails(&mut self, outs: &mut Outs) {
        let items = cards::thumbnail_items(self.shown.map(|(_, tab)| tab), &self.screens, &self.windows);
        if items == self.items {
            return;
        }
        self.items = items.clone();
        outs.push(Out::Do(Command::Thumbnails(items)));
    }

    /// A list came back: the images of items gone are dropped, the cards and the preview images
    /// follow it.
    fn listed(&mut self, ctx: &Ctx, outs: &mut Outs) {
        let listed = self
            .screens
            .iter()
            .map(|s| Thumbnail::Screen(s.path.clone()))
            .chain(self.windows.iter().map(|w| Thumbnail::Window(w.handle)))
            .collect();
        outs.push(Out::Do(Command::Prune(listed)));
        self.show(ctx, outs);
        self.sync_thumbnails(outs);
    }

    /// Shows the cards of both tabs in both panels (FR-008) from the lists and each panel's
    /// choices, and both Linux cards (chosen or not follows the same choices).
    fn show(&self, ctx: &Ctx, outs: &mut Outs) {
        // The windows picked in this run, never saved (recording FR-014, direct link FR-007).
        let (record, live) = (ctx.facts.recording.window, ctx.facts.live.window);
        outs.push(Out::Do(Command::ShowCards(Cards {
            record: PanelCards {
                screens: cards::screen_cards(&self.screens, record.is_some(), &ctx.settings.recording),
                windows: cards::window_cards(&self.windows, record),
            },
            stream: PanelCards {
                screens: cards::screen_cards(&self.screens, live.is_some(), &ctx.settings.live),
                windows: cards::window_cards(&self.windows, live),
            },
        })));
        for panel in PANELS {
            self.show_cast(panel, ctx, outs);
        }
    }

    /// The panel's Linux card from the kept state and the settings.
    fn show_cast(&self, panel: Panel, ctx: &Ctx, outs: &mut Outs) {
        let chosen = match panel {
            Panel::Record => ctx.settings.recording.source == settings::RecordSource::Screen,
            Panel::Stream => ctx.settings.live.source == settings::RecordSource::Screen,
        };
        let card = self.portal(panel).card.as_ref().map(|card| CastCard {
            name: match &card.name {
                ShownName::Given(name) => name.clone(),
                _ => String::new(),
            },
            window: card.window,
            size: card.size,
            chosen,
        });
        outs.push(Out::Do(Command::ShowCast(panel, card)));
    }

    fn show_casting(&self, panel: Panel, outs: &mut Outs) {
        outs.push(Out::Do(Command::ShowCasting(
            panel,
            self.portal(panel).asking.is_some(),
        )));
    }

    /// Opens the portal: the picker, or a restore by the saved token.
    fn ask(&mut self, panel: Panel, token: Option<String>, asking: Asking, outs: &mut Outs) {
        outs.push(Out::Do(Command::Ask {
            panel,
            token,
            picker: asking == Asking::Picker,
        }));
        self.portal_mut(panel).asking = Some(asking);
        self.show_casting(panel, outs);
    }

    /// The tab stops showing, or the app quits: the picker, the image's session and the stream
    /// close; the card stays for the run.
    fn close(&mut self, panel: Panel, outs: &mut Outs) {
        let portal = self.portal_mut(panel);
        portal.asking = None;
        portal.open = false;
        outs.push(Out::Do(Command::Close(panel)));
        self.show_casting(panel, outs);
    }

    /// An event of the panel's portal session.
    fn cast(&mut self, panel: Panel, asked: bool, news: CastNews, ctx: &Ctx, outs: &mut Outs) {
        if asked {
            self.answered(panel, news, ctx, outs);
            return;
        }
        match news {
            CastNews::Closed => {
                // The shared window closed, or the system's indicator stopped the sharing.
                log::info!("{}: portal session closed by the system", who(panel));
                let portal = self.portal_mut(panel);
                portal.open = false;
                portal.card = None;
                outs.push(Out::Do(Command::CloseOpen(panel)));
                outs.push(Out::Do(Command::ClearCastImage(panel)));
                self.show_cast(panel, ctx, outs);
            }
            other => log::debug!("{}: portal session: {other:?}", who(panel)),
        }
    }

    /// The picker was answered, or the restore came back.
    fn answered(&mut self, panel: Panel, news: CastNews, ctx: &Ctx, outs: &mut Outs) {
        let Some(asking) = self.portal_mut(panel).asking.take() else {
            return;
        };
        match news {
            CastNews::Started {
                name,
                window,
                size,
                token,
            } => {
                outs.push(Out::Do(Command::Opened(panel)));
                if let Some(token) = token {
                    outs.push(Out::Save(Edit::Token(panel, token)));
                }
                let portal = self.portal_mut(panel);
                portal.card = Some(Card::of(Stream { name, window, size }));
                portal.open = true;
                outs.push(Out::Do(Command::ClearCastImage(panel)));
                outs.push(Out::Tell(match asking {
                    Asking::Picker => Note::SourcePicked(panel, Pick::Cast),
                    Asking::Restore => Note::PanelCastChanged(panel),
                }));
                outs.push(Out::Do(Command::TakeImage(panel)));
            }
            CastNews::Cancelled | CastNews::Closed => {
                log::info!("{}: the picker was closed; the source stays as it was", who(panel));
                outs.push(Out::Do(Command::CloseAsking(panel)));
            }
            CastNews::Unavailable => {
                log::warn!("{}: no screen sharing portal", who(panel));
                outs.push(Out::Do(Command::CloseAsking(panel)));
                outs.push(Out::Do(Command::Unavailable(panel)));
            }
            CastNews::Failed(text) => {
                log::warn!("{}: the portal failed: {text}", who(panel));
                outs.push(Out::Do(Command::CloseAsking(panel)));
            }
        }
        self.show_cast(panel, ctx, outs);
        self.show_casting(panel, outs);
    }

    /// An event of the session taking the card's image: its size; an error closes it (the card
    /// keeps no image).
    fn shot(&mut self, panel: Panel, event: ScreenEvent, ctx: &Ctx, outs: &mut Outs) {
        match event {
            ScreenEvent::Playing { width, height, .. } => {
                if let Some(card) = &mut self.portal_mut(panel).card
                    && width > 0
                    && height > 0
                {
                    card.size = Some((width, height));
                    self.show_cast(panel, ctx, outs);
                    // Quality's Native items follow the size now known (direct link T048).
                    outs.push(Out::Tell(Note::PanelCastChanged(panel)));
                }
            }
            ScreenEvent::TurnedToWgc => {}
            ScreenEvent::Lost | ScreenEvent::Error(_) => {
                log::warn!("{}: the card's image was not taken: {event:?}", who(panel));
                outs.push(Out::Do(Command::CloseShot(panel)));
            }
        }
    }

    /// The card image's first frame: shown with round corners; its session closes (the stream
    /// stays open).
    fn shot_frame(&mut self, panel: Panel, still: Option<Still>, ctx: &Ctx, outs: &mut Outs) {
        outs.push(Out::Do(Command::CloseShot(panel)));
        let (Some(still), true) = (still, self.portal(panel).card.is_some()) else {
            log::warn!("{}: the card's first frame could not be read", who(panel));
            return;
        };
        outs.push(Out::Do(Command::KeepCastImage(panel, still)));
        self.show_cast(panel, ctx, outs);
    }

    /// A recording or live ended with its portal session alive: the panel's tab keeps it while it
    /// shows (with a card for it), else it closes.
    fn handed_back(&mut self, panel: Panel, stream: Stream, ctx: &Ctx, outs: &mut Outs) {
        let portal = self.portal_mut(panel);
        if !portal.shown || portal.open || portal.asking.is_some() {
            outs.push(Out::Do(Command::CloseHandedBack(panel)));
            return;
        }
        let fresh = portal.card.is_none();
        if fresh {
            portal.card = Some(Card::of(stream));
        }
        portal.open = true;
        outs.push(Out::Do(Command::KeepHandedBack(panel)));
        if fresh {
            outs.push(Out::Do(Command::TakeImage(panel)));
        }
        self.show_cast(panel, ctx, outs);
    }
}

impl Logic for SourceTabs {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        let mut outs = Vec::new();
        // The Record panel locks while recording (FR-004).
        let locked = |panel| panel == Panel::Record && !ctx.facts.recording.is_idle();
        match event {
            Event::PickScreen(panel, _)
            | Event::PickWindow(panel, _)
            | Event::Choose(panel)
            | Event::CastPicked(panel)
                if locked(panel) => {}
            Event::ViewChanged => outs.push(Out::Do(Command::ReadView)),
            Event::Viewed(view) => {
                self.viewed(view, ctx, &mut outs);
                outs.push(Out::Tell(Note::PanelsViewed {
                    record: view.record_open,
                    stream: view.stream_open,
                }));
            }
            Event::Show => self.show(ctx, &mut outs),
            Event::PickScreen(panel, index) => {
                if let Some(screen) = self.screens.get(index) {
                    outs.push(Out::Tell(Note::SourcePicked(panel, Pick::Screen(screen.path.clone()))));
                }
            }
            Event::PickWindow(panel, index) => {
                if let Some(window) = self.windows.get(index) {
                    outs.push(Out::Tell(Note::SourcePicked(
                        panel,
                        Pick::Window {
                            handle: window.handle,
                            app: window.app.clone(),
                        },
                    )));
                }
            }
            Event::Screens(screens) => {
                self.listing = false;
                let screens = cards::by_place(screens);
                self.screens = cards::keep_places(&self.screens, screens, |s| s.path.clone());
                self.listed(ctx, &mut outs);
            }
            Event::Windows(windows) => {
                self.listing = false;
                self.windows = cards::keep_places(&self.windows, windows, |w| w.handle);
                let icons = self.windows.iter().map(|w| (w.handle, w.icon.clone())).collect();
                outs.push(Out::Do(Command::Icons(icons)));
                self.listed(ctx, &mut outs);
            }
            Event::ListFailed => self.listing = false,
            Event::Image(item, rgba) => {
                let listed = match &item {
                    Thumbnail::Screen(path) => self.screens.iter().any(|s| &s.path == path),
                    Thumbnail::Window(handle) => self.windows.iter().any(|w| w.handle == *handle),
                };
                // An image of an item no longer listed, or taken after its tab closed, is dropped.
                if listed && self.items.contains(&item) {
                    let panel = self.shown.map_or(Panel::Record, |(panel, _)| panel);
                    outs.push(Out::Do(Command::KeepImage { item, rgba, panel }));
                    self.show(ctx, &mut outs);
                }
            }
            Event::Choose(panel) => {
                if self.portal(panel).asking.is_none() {
                    self.ask(panel, None, Asking::Picker, &mut outs);
                }
            }
            Event::CastPicked(panel) => {
                if self.portal(panel).card.is_some() {
                    outs.push(Out::Tell(Note::SourcePicked(panel, Pick::Cast)));
                }
            }
            Event::Cast { panel, asked, news } => self.cast(panel, asked, news, ctx, &mut outs),
            Event::Shot { panel, event, .. } => self.shot(panel, event, ctx, &mut outs),
            Event::ShotFrame { panel, still, .. } => self.shot_frame(panel, still, ctx, &mut outs),
            Event::Lend(panel) => {
                self.portal_mut(panel).open = false;
                outs.push(Out::Do(Command::Lend(panel)));
            }
            Event::Discard(panel) => outs.push(Out::Do(Command::Discard(panel))),
            Event::Return(panel) => outs.push(Out::Do(Command::TakeBack(panel))),
            Event::HandedBack(panel, stream) => self.handed_back(panel, stream, ctx, &mut outs),
            Event::Tick => {
                if let (Some((_, tab)), Some(at)) = (self.shown, self.next_list)
                    && ctx.now >= at
                {
                    self.list(tab, ctx.now, &mut outs);
                }
            }
            Event::Exiting => {
                for panel in PANELS {
                    self.close(panel, &mut outs);
                }
            }
            Event::CastTab(panel) => {
                outs.push(Out::Save(Edit::SourceCategory(panel)));
                outs.push(Out::Do(Command::ShowCastTab(panel)));
            }
            Event::CastTabShown { view, window } => {
                if window {
                    outs.push(Out::Tell(Note::WindowAsked));
                }
                self.viewed(view, ctx, &mut outs);
            }
        }
        outs
    }

    fn next_wake(&self) -> Option<Instant> {
        self.shown.and(self.next_list)
    }

    fn publish(&self, facts: &mut Facts) {
        let cast = |portal: &Portal| PanelCast {
            source: portal
                .card
                .as_ref()
                .map(|card| (card.name.clone(), card.size.unwrap_or((0, 0)))),
            open: portal.open,
        };
        facts.source_tabs = Casts {
            record: cast(&self.record),
            stream: cast(&self.stream),
        };
    }
}

#[cfg(test)]
mod tests;
