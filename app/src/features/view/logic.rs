//! **View in preview** (recording T043, FR-015, research R17; direct link T050, FR-004): while
//! recording or streaming a source that is not the preview's device, the video area shows that
//! source instead of the preview's, with its bubbles and ambient light, until **Back to preview**
//! or the recording's or the live's end. The recording's and the live's buttons each show their
//! own source and the last pressed wins ([`View::viewing`] names whose source shows). The video
//! thread takes the viewed session's frames (`Inbox::set_session`); the preview's own session is
//! untouched, its frames just not taken. A device's session presents through the hub while
//! viewed; a screen, window or cast gives its frames through its session's view tap, which `App`
//! makes and removes with the screen sessions until they move (plan step 8). A minimized window
//! shows "Window minimized" (FR-013) and a missing device or screen its disconnected state
//! (FR-013a) instead of frames. The toolbar names the viewed source with its selects disabled.
//!
//! The view also says what the video area shows: the preview's state message, or the viewed
//! source's ([`State`]), and the source the info bubbles describe ([`shown`]).

use crate::core::{Ctx, Facts, Logic, NoEdit, Note, Out};
use crate::features::bubbles::logic::Shown;
use crate::features::preview::logic::{PreviewState, Published as PreviewFact};
use crate::render::Feed;
use crate::services::screens::Consumer;

/// What the video area shows of the viewed source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    Video,
    /// A recorded window is minimized (FR-013).
    Minimized,
    /// The recorded device or screen is missing (FR-013a).
    Missing,
}

/// The viewed source: its session, size and rate, shown name and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewed {
    /// The session number its frames carry.
    pub number: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub name: String,
    pub shows: Shows,
}

impl Viewed {
    /// The video thread's feed: none while the source shows a state instead of frames.
    pub fn feed(&self) -> Option<Feed> {
        (self.shows == Shows::Video).then(|| Feed {
            session: self.number,
            fps: f64::from(self.fps.max(1)),
            gpu_performance: true,
        })
    }

    /// The source as a mode, for the bubbles' size, tags and rate and the toolbar's Mode.
    pub fn mode(&self) -> Option<capture::Mode> {
        (self.width > 0 && self.height > 0).then(|| capture::Mode {
            width: self.width,
            height: self.height,
            fps: (i32::try_from(self.fps.max(1)).unwrap_or(i32::MAX), 1),
            format: capture::mode::Format::Nv12,
        })
    }

    /// What the bubbles describe: the source while its frames show, once its size is known.
    fn shown(&self) -> Option<Shown> {
        self.mode().filter(|_| self.shows == Shows::Video).map(|mode| Shown {
            name: self.name.clone(),
            mode,
        })
    }
}

/// What the recording or the live holds, as `App` reports it until they move (plan steps 8-10).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    /// It records, or is live.
    pub running: bool,
    /// It holds a screen, window or cast.
    pub screen: bool,
    /// The device it holds.
    pub device: Option<String>,
    /// What **View in preview** shows of its source.
    pub viewed: Option<Viewed>,
}

/// The recording's and the live's sources, reported by `App` with each event.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    pub recording: Held,
    pub live: Held,
    /// The recording holds a device: "Recording continues" under a hidden preview (spec #6
    /// FR-008).
    pub recording_continues: bool,
}

impl Sources {
    fn held(&self, consumer: Consumer) -> &Held {
        match consumer {
            Consumer::Recording => &self.recording,
            Consumer::Live => &self.live,
        }
    }
}

/// **View in preview** shows in `consumer`'s footer (recording FR-015, direct link FR-004):
/// recording or streaming a screen, window or cast, or a device that is not the one the toolbar
/// shows.
fn can_view(consumer: Consumer, sources: &Sources, preview: &PreviewFact) -> bool {
    let held = sources.held(consumer);
    held.running && (held.screen || viewable_device(held, preview).is_some())
}

/// The device `held` holds, when it is not the one the toolbar shows (also while it is
/// disconnected or failed).
fn viewable_device<'a>(held: &'a Held, preview: &PreviewFact) -> Option<&'a str> {
    let id = held.device.as_deref()?;
    (preview.shown_device() != Some(id)).then_some(id)
}

/// The footers' buttons and the toolbar while viewing (recording FR-015, direct link FR-004).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Controls {
    /// The recording's button shows.
    pub recording_can: bool,
    /// It reads **Back to preview**: its source shows.
    pub recording_viewing: bool,
    pub live_can: bool,
    pub live_viewing: bool,
    /// The viewed source's name in the toolbar; empty while the preview's device shows.
    pub source: String,
    /// The viewed source's size and rate in the toolbar.
    pub mode: String,
}

/// The video area's state message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The preview's state with its device's name. `waiting`: before the monitor's first list the
    /// video area waits as when opening (no message), unless the user hid the preview (preview
    /// extras FR-011).
    Preview {
        state: PreviewState,
        name: String,
        waiting: bool,
    },
    /// The viewed source's frames or state (recording FR-013, FR-013a).
    Viewed { shows: Shows, name: String },
}

/// What the video area's state shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub message: Message,
    /// "Recording continues" under the hidden preview (spec #6 FR-008).
    pub continues: bool,
}

/// Whose source the video area shows, and the feed of the preview's own.
#[derive(Debug, Default)]
pub struct View {
    /// The recording's or the live's source shows instead of the preview's: the last pressed.
    viewing: Option<Consumer>,
    /// The session the preview's video comes from, given to the video thread unless the
    /// recording's or the live's source shows.
    preview_feed: Option<Feed>,
    /// What the bubbles describe of the viewed source, as last reported.
    shown: Option<Shown>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// `consumer`'s **View in preview**, or a live's new source while it was viewed: its source
    /// takes the place of the other one's (the last pressed wins).
    Start(Consumer, Sources),
    /// `consumer`'s **Back to preview**, or its source let go (the recording's or the live's end,
    /// a new pick): back to the preview's own device.
    End(Consumer, Sources),
    /// `consumer`'s source changed its session or what it shows (a reopen, a minimized window, a
    /// missing source): while it shows, the video area follows.
    Changed(Consumer, Sources),
    /// The footers' buttons and the toolbar may have changed (the preview's device, a recording's
    /// or a live's state).
    Show(Sources),
    /// The video area's state message is shown again (the preview's state, the language).
    ShowState(Sources),
    /// The preview's session (or the test video's) opened: its frames show unless another source
    /// is viewed.
    PreviewOpened(Feed),
    /// The preview let its session go: the video area lets its frames go unless another source
    /// is viewed.
    PreviewClosed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// The video thread takes frames from this session, or none.
    SetSession(Option<Feed>),
    /// The video thread lets the last picture go.
    ClearVideo,
    /// The hub presents (or stops presenting) a device's session while it is viewed.
    MarkDevice {
        id: String,
        viewed: bool,
    },
    ShowControls(Controls),
    ShowState(State),
}

/// What the view tells others: whose source the video area shows, and what of it.
#[derive(Debug, Clone, Default)]
pub struct Published {
    /// The recording's or the live's source shows instead of the preview's (read by `App`: the
    /// power and the live until they move).
    pub viewing: Option<Consumer>,
    /// What the bubbles describe of the viewed source.
    pub shown: Option<Shown>,
}

/// What the video area shows, for the info bubbles (FR-016): the preview's device while it plays,
/// or the source **View in preview** shows (recording FR-015).
pub fn shown(facts: &Facts) -> Option<Shown> {
    if facts.view.viewing.is_some() {
        return facts.view.shown.clone();
    }
    let preview = &facts.preview;
    preview
        .source()
        .filter(|_| preview.state() == PreviewState::Playing)
        .map(|s| Shown {
            name: s.device,
            mode: s.mode,
        })
}

type Outs = Vec<Out<Command, NoEdit>>;

impl View {
    /// Lets `consumer`'s viewed source go: its device no longer presented for the view.
    fn stop(&mut self, consumer: Consumer, sources: &Sources, outs: &mut Outs) {
        log::info!("{}: back to preview", consumer.name());
        self.viewing = None;
        self.shown = None;
        if let Some(id) = &sources.held(consumer).device {
            outs.push(Out::Do(Command::MarkDevice {
                id: id.clone(),
                viewed: false,
            }));
        }
    }

    fn start(&mut self, consumer: Consumer, sources: &Sources, ctx: &Ctx) -> Outs {
        if self.viewing == Some(consumer) || !can_view(consumer, sources, &ctx.facts.preview) {
            return Vec::new();
        }
        let mut outs = Vec::new();
        if let Some(other) = self.viewing {
            self.stop(other, sources, &mut outs);
        }
        log::info!("{}: view in preview", consumer.name());
        self.viewing = Some(consumer);
        if let Some(id) = viewable_device(sources.held(consumer), &ctx.facts.preview) {
            outs.push(Out::Do(Command::MarkDevice {
                id: id.to_string(),
                viewed: true,
            }));
        }
        outs.extend(self.changed(consumer, sources, ctx));
        outs
    }

    fn end(&mut self, consumer: Consumer, sources: &Sources, ctx: &Ctx) -> Outs {
        if self.viewing != Some(consumer) {
            return Vec::new();
        }
        let mut outs = Vec::new();
        self.stop(consumer, sources, &mut outs);
        outs.push(Out::Do(Command::SetSession(self.preview_feed)));
        outs.push(Out::Do(Command::ClearVideo));
        outs.push(Out::Tell(Note::NewSource));
        outs.extend(self.show(sources, ctx));
        outs.extend(self.show_state(sources, ctx));
        outs
    }

    /// While `consumer`'s source shows, the video thread takes what it shows now, and the video
    /// area, toolbar and bubbles follow. `App` makes its screen's view tap after this, once the
    /// video thread takes the session's frames and the old picture is gone.
    fn changed(&mut self, consumer: Consumer, sources: &Sources, ctx: &Ctx) -> Outs {
        if self.viewing != Some(consumer) {
            return Vec::new();
        }
        let Some(viewed) = &sources.held(consumer).viewed else {
            return Vec::new();
        };
        log::info!(
            "{}: viewing session {} ({:?}, {}x{}@{})",
            consumer.name(),
            viewed.number,
            viewed.shows,
            viewed.width,
            viewed.height,
            viewed.fps
        );
        let mut outs = vec![
            Out::Do(Command::SetSession(viewed.feed())),
            Out::Do(Command::ClearVideo),
            Out::Tell(Note::NewSource),
        ];
        outs.extend(self.show(sources, ctx));
        outs.extend(self.show_state(sources, ctx));
        outs
    }

    /// The viewed source as reported now.
    fn viewed<'a>(&self, sources: &'a Sources) -> Option<&'a Viewed> {
        sources.held(self.viewing?).viewed.as_ref()
    }

    /// Each footer's button shows while it can view, reading **Back to preview** while its source
    /// shows; the toolbar names the viewed source and its mode.
    fn show(&mut self, sources: &Sources, ctx: &Ctx) -> Outs {
        let viewed = self.viewed(sources);
        self.shown = viewed.and_then(Viewed::shown);
        let preview = &ctx.facts.preview;
        let controls = Controls {
            recording_can: can_view(Consumer::Recording, sources, preview),
            recording_viewing: self.viewing == Some(Consumer::Recording),
            live_can: can_view(Consumer::Live, sources, preview),
            live_viewing: self.viewing == Some(Consumer::Live),
            source: viewed.map(|v| v.name.clone()).unwrap_or_default(),
            mode: viewed
                .and_then(Viewed::mode)
                .map(|m| format!("{} · {}", m.size_text(), capture::mode::rate_text(m.fps)))
                .unwrap_or_default(),
        };
        vec![Out::Do(Command::ShowControls(controls))]
    }

    /// The preview's state, or the viewed source's; then the bubbles and what follows the video
    /// area's state outside the view.
    fn show_state(&mut self, sources: &Sources, ctx: &Ctx) -> Outs {
        let viewed = self.viewed(sources);
        self.shown = viewed.and_then(Viewed::shown);
        let message = match viewed {
            Some(viewed) => Message::Viewed {
                shows: viewed.shows,
                name: viewed.name.clone(),
            },
            None => {
                let preview = &ctx.facts.preview;
                let state = preview.state();
                let name = match &state {
                    PreviewState::Blocked { device, .. } => {
                        device.as_deref().map(|id| preview.name(id)).unwrap_or_default()
                    }
                    PreviewState::Opening(id)
                    | PreviewState::InUse(id)
                    | PreviewState::Disconnected(id)
                    | PreviewState::NoSignal(id)
                    | PreviewState::Failed(id) => preview.name(id),
                    PreviewState::NoDevices | PreviewState::Playing | PreviewState::NoSource | PreviewState::Hidden => {
                        String::new()
                    }
                };
                let waiting =
                    self.viewing.is_none() && !preview.listed() && preview.monitor() && !preview.preview_hidden();
                Message::Preview { state, name, waiting }
            }
        };
        let continues = sources.recording_continues
            && matches!(
                &message,
                Message::Preview {
                    state: PreviewState::Hidden,
                    waiting: false,
                    ..
                }
            );
        vec![
            Out::Do(Command::ShowState(State { message, continues })),
            Out::Tell(Note::InfoDue),
            Out::Tell(Note::StateShown),
        ]
    }
}

impl Logic for View {
    type Event = Event;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        match event {
            Event::Start(consumer, sources) => self.start(consumer, &sources, ctx),
            Event::End(consumer, sources) => self.end(consumer, &sources, ctx),
            Event::Changed(consumer, sources) => self.changed(consumer, &sources, ctx),
            Event::Show(sources) => self.show(&sources, ctx),
            Event::ShowState(sources) => self.show_state(&sources, ctx),
            Event::PreviewOpened(feed) => {
                self.preview_feed = Some(feed);
                if self.viewing.is_some() {
                    return Vec::new();
                }
                vec![Out::Do(Command::SetSession(Some(feed)))]
            }
            // While another source shows, its frames stay (recording FR-015).
            Event::PreviewClosed => {
                self.preview_feed = None;
                if self.viewing.is_some() {
                    return Vec::new();
                }
                vec![
                    Out::Do(Command::SetSession(None)),
                    Out::Do(Command::ClearVideo),
                    Out::Tell(Note::NewSource),
                ]
            }
        }
    }

    fn publish(&self, facts: &mut Facts) {
        facts.view = Published {
            viewing: self.viewing,
            shown: self.shown.clone(),
        };
    }
}

#[cfg(test)]
mod tests;
