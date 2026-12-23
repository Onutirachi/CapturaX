//! `App`'s side of the live (`crate::features::live`) until **View in preview**'s buttons, the
//! pending changes, "Starting…" and Access leave it (code structure T038 commit 4, T039): the
//! Stream panel's Go live and Apply handed to the live, which chooses and holds its source;
//! **View in preview** across an Apply; the pending changes; "Starting…" and the port's lock; what
//! follows the live's footer outside the Stream panel; and Escape over the panel's sheet.

use std::time::Instant;

use slint::Global;

use super::App;
use crate::features::live::logic::{self as live, Event, GoFrom};
use crate::services::screens::Consumer as ScreenConsumer;
use crate::ui::{Category, Prefs, RecordSheet, Stream};

/// A Streaming row the settings open lit (FR-013, FR-033): its `Prefs.streaming-flag`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingRow {
    Port = 0,
    PublicAddress = 1,
}

/// The Stream panel's buttons that need `App` until **View in preview** leaves it (FR-004, also
/// in the dock's popover, FR-002), and the Access category until it moves (T039).
#[derive(Debug, Clone)]
pub enum StreamUi {
    GoLive(GoFrom),
    /// The footer's **Apply** (FR-006).
    Apply,
    /// The footer's **View in preview** / **Back to preview** (FR-004).
    View,
    /// A change in the Access category (FR-012).
    Access(super::access::AccessUi),
}

/// What `App` keeps of the live until **View in preview** and the pending changes move.
#[derive(Default)]
pub struct Lives {
    /// The pending changes the panel shows.
    shown_pending: live::Pending,
    /// **View in preview** showed the live when an Apply began: it shows the new source.
    viewed: bool,
}

impl App {
    /// Where the live is, as it publishes it.
    pub(super) fn live(&self) -> &live::Published {
        &self.router.facts().live
    }

    /// The settings on Streaming with `row` lit until the pointer passes over it or the panel
    /// closes (FR-013, FR-033); the panel takes the place of the Stream panel.
    pub(super) fn open_streaming_settings(&mut self, row: StreamingRow) {
        let prefs = Prefs::get(&self.ui.app);
        prefs.set_settings_category(Category::Streaming);
        prefs.set_streaming_flag(row as i32);
        self.ui.app.set_settings_open(true);
        self.request_redraw();
    }

    pub(super) fn stream_ui(&mut self, ui: StreamUi) {
        match ui {
            StreamUi::GoLive(from) => self.go_live(from),
            StreamUi::Apply => self.live_event(Event::ApplyAsked),
            StreamUi::View => self.toggle_view(ScreenConsumer::Live),
            StreamUi::Access(ui) => self.access_ui(ui),
        }
        self.show_pending();
    }

    /// Hands an event to the live at once, where today's code needs its answer before it goes on.
    pub(super) fn live_event(&mut self, event: Event) {
        self.handle_now(event.into());
    }

    /// **Go live**, the Live key or a notice's **Try again** (FR-019, FR-033): the live chooses its
    /// source and holds it.
    pub(super) fn go_live(&mut self, from: GoFrom) {
        self.live_event(Event::GoAsked(from));
    }

    /// The categories whose saved choices wait for Apply; none without a live.
    pub(super) fn live_pending(&self) -> live::Pending {
        self.live().machine.pending(&self.live_choices())
    }

    /// The panel's orange dots and the footer's **Apply** (FR-006), set when they changed. Called
    /// after each choice (`LiveChoicesChanged`), and each second during a live for what changes by
    /// itself (the preview's input joining the Audio list, a portal pick's new token).
    pub(super) fn show_pending(&mut self) {
        let pending = if self.live().machine.is_live() {
            self.live_pending()
        } else {
            live::Pending::default()
        };
        if self.lives.shown_pending == pending {
            return;
        }
        self.lives.shown_pending = pending;
        let stream = Stream::get(&self.ui.app);
        stream.set_pending(slint::ModelRc::new(slint::VecModel::from(pending.to_vec())));
        stream.set_can_apply(pending.contains(&true));
        self.request_redraw();
    }

    /// The choices a live would run with now (the live's rule, `live::choices_now`).
    fn live_choices(&self) -> live::Choices {
        let facts = self.router.facts();
        live::choices_now(
            &self.store.get(),
            facts.live.window,
            facts.live.window_audio.as_ref(),
            facts,
            platform::screencast::ScreenCast::available(),
            &crate::panels::source::sessions(facts, &self.sources),
        )
    }

    /// An Apply asks for its source (`LiveSwap`): whether **View in preview** shows the live is
    /// noted first.
    pub(super) fn live_swap_viewed(&mut self) {
        self.lives.viewed = self.viewing() == Some(ScreenConsumer::Live);
    }

    /// The Apply's new source gives frames (`LiveSwapped`): the view follows, the new source or the
    /// session opened again.
    pub(super) fn live_swapped(&mut self) {
        if std::mem::take(&mut self.lives.viewed) && self.viewing().is_none() {
            self.start_view(ScreenConsumer::Live);
        } else {
            self.view_changed(ScreenConsumer::Live);
        }
    }

    /// The running live takes a new viewer limit (FR-017); 0 is unlimited.
    pub(super) fn live_set_viewer_limit(&self, limit: u32) {
        self.features.live_ref().set_viewer_limit(limit);
    }

    /// The live's server holds the port.
    pub(super) fn live_server_bound(&self) -> bool {
        self.features.live_ref().bound()
    }

    /// The port was bound (`LiveBound`): Access gathers at Go live, the lookup waiting for the
    /// router (FR-013); or refused: Access shows the port closed.
    pub(super) fn live_bound(&mut self, bound: bool) {
        if bound {
            self.access_live_started(Instant::now());
        } else {
            self.gather_access(false);
        }
    }

    /// The live's footer was shown (`LiveShown`): the tray and the taskbar (FR-037), **View in
    /// preview** (FR-004) and the pending changes follow.
    pub(super) fn live_shown(&mut self) {
        self.show_activity();
        self.show_view();
        self.show_pending();
        self.request_redraw();
    }

    /// **Go live** reads "Starting…" while a start is under way: the source opening, or the
    /// server waiting for its first key chunk (FR-004); the port is the live's until its server
    /// has closed (FR-030). Checked on every loop turn.
    pub(super) fn show_live_starting(&self) {
        let machine = &self.live().machine;
        let starting = machine.is_starting() || (machine.is_idle() && self.live_source_waiting());
        let locked = starting || !machine.is_idle();
        let stream = Stream::get(&self.ui.app);
        let prefs = Prefs::get(&self.ui.app);
        if stream.get_starting() != starting || prefs.get_streaming_port_locked() != locked {
            stream.set_starting(starting);
            prefs.set_streaming_port_locked(locked);
            self.request_redraw();
        }
    }

    /// Escape over a sheet of the Audio category closes the sheet, not the panel. True when it
    /// did.
    pub(super) fn close_stream_sheet(&mut self) -> bool {
        let stream = Stream::get(&self.ui.app);
        if !self.ui.app.get_stream_open() || stream.get_sheet() == RecordSheet::None {
            return false;
        }
        stream.set_sheet(RecordSheet::None);
        self.request_redraw();
        true
    }

    /// At the app's start: the openings an earlier run left (a crash during a live) are closed
    /// (FR-016).
    pub fn clean_router(&mut self) {
        self.live_event(Event::Clean);
    }
}
