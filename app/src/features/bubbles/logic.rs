//! The info bubbles (device preview FR-016, FR-017; preview extras FR-015 to FR-017): when they
//! appear, what they show, their displays and where they sit. They show while a source plays, after
//! the video's fade-in and its own first second with frames, so the four slide in together.

pub mod arrangement;
pub mod latency;

use std::time::{Duration, Instant};

use settings::{Arrangement, BubbleKind, FpsDisplay, LatencyDisplay, ModeDisplay, Settings};

use crate::core::{Apply, Ctx, Logic, Note, Out};
use crate::stats::Summary;

/// The refresh the latency estimate assumes while the window's monitor is unknown.
const UNKNOWN_REFRESH: f64 = 1.0 / 60.0;

/// What the video area shows: the source's name and mode (the preview's device, or the source
/// **View in preview** shows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub name: String,
    pub mode: capture::Mode,
}

/// The mode bubble's name tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tag {
    /// A standard's name, with the ratio family that gives the tag its fill.
    Named { name: String, family: String },
    /// No standard: the interface's Custom text.
    Custom,
}

/// What the bubbles show; empty (hidden) by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    pub size: String,
    /// `None` while hidden.
    pub tag: Option<Tag>,
    pub aspect: String,
    pub fps: String,
    pub latency: String,
    /// The latency's parts for its tooltip, once a second with frames came.
    pub parts: Option<latency::LatencyParts>,
}

/// When the bubbles may show.
#[derive(Debug)]
pub struct Bubbles {
    /// When a new source's bubbles may show: after the video's fade-in (preview extras FR-017).
    info_at: Option<Instant>,
    /// The source's first second with frames came: its bubbles show, all four together.
    ready: bool,
    /// The video thread's summary of the last second.
    second: Summary,
}

impl Default for Bubbles {
    fn default() -> Self {
        Self {
            info_at: None,
            ready: false,
            second: Summary::EMPTY,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The video thread's summary of the last second (FR-016).
    Second(Summary),
    /// The preview's state changed; `plays`: a device plays now, its bubbles wait for the video's
    /// fade-in (preview extras FR-017).
    PreviewState {
        plays: bool,
    },
    /// The video area takes another source: its bubbles wait for its own first second.
    NewSource,
    /// What the video area shows may have changed: the bubbles show what the view publishes.
    Show,
    /// The fade-in's end.
    Tick,
    /// A display chosen from a bubble's menu (FR-016a, FR-017).
    LatencyPicked(LatencyDisplay),
    FpsPicked(FpsDisplay),
    ModePicked(ModeDisplay),
    /// A bubble pinned or unpinned, from its Pin toggle or menu item (preview extras FR-015).
    PinToggled(BubbleKind),
    /// A bubble dragged to a corner, at an index of that corner's list (preview extras FR-015).
    Moved {
        kind: BubbleKind,
        corner: usize,
        index: usize,
    },
    /// The Info bubbles row's Reset (preview extras FR-016).
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Show(Info),
    /// The layout takes the arrangement's arrays (preview extras research R6).
    ShowArrangement(Arrangement),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Latency(LatencyDisplay),
    Fps(FpsDisplay),
    Mode(ModeDisplay),
    Arrangement(Arrangement),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match self {
            Self::Latency(display) => settings.overlay.latency = *display,
            Self::Fps(display) => settings.overlay.fps = *display,
            Self::Mode(display) => settings.overlay.mode = *display,
            Self::Arrangement(arrangement) => settings.overlay.bubbles = arrangement.clone(),
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

impl Bubbles {
    /// What the bubbles show for `shown`: nothing before the fade-in's end and the source's first
    /// second with frames.
    fn info(&mut self, shown: Option<Shown>, ctx: &Ctx) -> Info {
        let playing = shown.is_some() && self.info_at.is_none();
        self.ready |= playing && self.second.latency_ms.is_some();
        let Some(shown) = shown.filter(|_| playing && self.ready) else {
            return Info::default();
        };
        let tags = shown.mode.tags();
        let tag = match tags.name {
            Some(name) => Tag::Named {
                name: name.into(),
                family: tags.family.map_or_else(|| "custom".into(), |f| f.to_string()),
            },
            None => Tag::Custom,
        };
        let mut info = Info {
            size: shown.mode.size_text(),
            tag: Some(tag),
            aspect: tags.aspect.to_string(),
            name: shown.name,
            ..Info::default()
        };
        if let Some(measured) = self.second.latency_ms {
            let overlay = &ctx.settings.overlay;
            // The estimate (data-model.md "Latency estimate"): no platform call reports variable
            // refresh in this spec, so `vrr` is false; the calibration absorbs it.
            let estimated = latency::estimate(
                ctx.os,
                Duration::from_secs_f64(1.0 / shown.mode.fps_f64()),
                ctx.facts
                    .monitor_refresh
                    .unwrap_or(Duration::from_secs_f64(UNKNOWN_REFRESH)),
                false,
                latency::calibration(ctx.os),
            );
            let measured = Duration::from_secs_f64(measured / 1e3);
            info.fps = latency::fps_text(overlay.fps, self.second.presented, shown.mode.fps);
            info.latency = latency::latency_text(overlay.latency, measured, estimated);
            info.parts = Some(latency::LatencyParts::new(measured, estimated));
        }
        info
    }

    /// Saves the arrangement `change` makes of the saved one, and shows it.
    fn arrange(ctx: &Ctx, change: impl FnOnce(&mut Arrangement)) -> Outs {
        let mut arrangement = ctx.settings.overlay.bubbles.clone();
        change(&mut arrangement);
        vec![
            Out::Save(Edit::Arrangement(arrangement.clone())),
            Out::Do(Command::ShowArrangement(arrangement)),
        ]
    }
}

impl Logic for Bubbles {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        match event {
            Event::Second(summary) => {
                self.second = summary;
                vec![Out::Tell(Note::InfoDue)]
            }
            Event::PreviewState { plays } => {
                self.info_at = plays.then(|| ctx.now + crate::render::FADE);
                Vec::new()
            }
            Event::NewSource => {
                self.second = Summary::EMPTY;
                self.ready = false;
                Vec::new()
            }
            Event::Show => {
                let shown = crate::features::view::logic::shown(ctx.facts);
                vec![Out::Do(Command::Show(self.info(shown, ctx)))]
            }
            Event::Tick => match self.info_at {
                Some(at) if at <= ctx.now => {
                    self.info_at = None;
                    vec![Out::Tell(Note::InfoDue)]
                }
                _ => Vec::new(),
            },
            Event::LatencyPicked(display) => vec![Out::Save(Edit::Latency(display)), Out::Tell(Note::InfoDue)],
            Event::FpsPicked(display) => vec![Out::Save(Edit::Fps(display)), Out::Tell(Note::InfoDue)],
            // The bubble shows its tags itself; only the setting is stored.
            Event::ModePicked(display) => vec![Out::Save(Edit::Mode(display))],
            // Saved at once; the layout takes the new arrays (FR-016).
            Event::PinToggled(kind) => Self::arrange(ctx, |a| arrangement::toggle_pin(a, kind)),
            Event::Moved { kind, corner, index } => {
                Self::arrange(ctx, |a| arrangement::move_to(a, kind, corner, index))
            }
            // The display choices stay.
            Event::Reset => Self::arrange(ctx, |a| *a = Arrangement::default()),
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        self.info_at
    }
}

#[cfg(test)]
mod tests;
