//! The video's backdrop (F56, F57; preview extras FR-001 to FR-005): the background, the watermark,
//! the shadow and the ambient light, saved as they change. What the video thread draws around the
//! video is read from the settings at each draw ([`Look`]): they are its only source, saved before
//! the next event.

use settings::Settings;

use crate::core::{Apply, Ctx, Logic, Out};

/// The watermark's opacity over the background (data-model.md "Video backdrop").
const WATERMARK_OPACITY: f32 = 0.06;

/// What the video thread draws around the video, from the settings (F56, F57).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub black: bool,
    pub watermark: bool,
    /// The shadow is drawn: Always, or With ambient light (the video thread fades it with the
    /// ambient light, preview extras FR-005).
    pub shadow: bool,
    /// The shadow is With ambient light.
    pub shadow_ambient: bool,
    /// The ambient light is on (preview extras FR-001).
    pub ambient: bool,
    /// The ambient light's intensity in percent (FR-001a).
    pub ambient_intensity: u8,
}

impl Look {
    /// The watermark's color and opacity for the scene: the ground's text tone (white on the dark
    /// theme and on black, black on the light theme) at 6%, none when off (data-model.md "Video
    /// backdrop"). `dark`: the dark theme shows.
    pub fn watermark(&self, dark: bool) -> [f32; 4] {
        if !self.watermark {
            return [0.0; 4];
        }
        let light = !self.black && !dark;
        let tone = if light { 0.0 } else { 1.0 };
        [tone, tone, tone, WATERMARK_OPACITY]
    }

    /// The shadow's strength: half on the light theme's ground, where a black shadow looks dirty;
    /// none when off. With ambient light it is the full strength: the video thread multiplies it
    /// by the ambient light's toggle fade (`Scene.shadow_ambient`, preview extras FR-005).
    pub fn shadow_strength(&self, dark: bool) -> f32 {
        if !self.shadow {
            0.0
        } else if !self.black && !dark {
            0.5
        } else {
            1.0
        }
    }
}

impl From<&settings::Preview> for Look {
    fn from(p: &settings::Preview) -> Self {
        Self {
            black: p.background == settings::Background::Black,
            watermark: p.watermark,
            shadow: p.shadow != settings::Shadow::Off,
            shadow_ambient: p.shadow == settings::Shadow::Ambient,
            ambient: p.ambient,
            ambient_intensity: p.ambient_intensity,
        }
    }
}

/// The wheel's moves over the ambient light button not yet a whole notch.
#[derive(Debug, Default)]
pub struct Backdrop {
    wheel: crate::audio::Wheel,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The settings panel's Background (F56).
    Background(settings::Background),
    /// The settings panel's Watermark (F56).
    Watermark(bool),
    /// The settings panel's Shadow (F57; preview extras FR-005).
    Shadow(settings::Shadow),
    /// The ambient light on or off and its intensity (0–100), from its dock button (preview extras
    /// FR-001, FR-001a).
    Ambient { intensity: u8, on: bool },
    /// The wheel over the ambient light button, in logical pixels (FR-001a).
    Wheel(f32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// The interface and the next scene take the look.
    Show(Look),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Background(settings::Background),
    Watermark(bool),
    Shadow(settings::Shadow),
    Ambient { intensity: u8, on: bool },
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        let preview = &mut settings.preview;
        match *self {
            Self::Background(background) => preview.background = background,
            Self::Watermark(on) => preview.watermark = on,
            Self::Shadow(shadow) => preview.shadow = shadow,
            Self::Ambient { intensity, on } => {
                preview.ambient = on;
                preview.ambient_intensity = intensity;
            }
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

/// Saves `edit` and shows the look it leaves.
fn change(edit: Edit, ctx: &Ctx) -> Outs {
    let mut settings = ctx.settings.clone();
    edit.apply(&mut settings);
    vec![Out::Save(edit), Out::Do(Command::Show(Look::from(&settings.preview)))]
}

impl Logic for Backdrop {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        match event {
            Event::Background(background) => change(Edit::Background(background), ctx),
            Event::Watermark(on) => change(Edit::Watermark(on), ctx),
            Event::Shadow(shadow) => change(Edit::Shadow(shadow), ctx),
            Event::Ambient { intensity, on } => change(Edit::Ambient { intensity, on }, ctx),
            // ±5 % a notch, turning the light on, as with the slider (FR-001a).
            Event::Wheel(delta) => match self.wheel.notches(delta) {
                0 => Vec::new(),
                notches => {
                    let intensity = ::audio::volume::wheel(ctx.settings.preview.ambient_intensity, notches);
                    change(Edit::Ambient { intensity, on: true }, ctx)
                }
            },
        }
    }
}

#[cfg(test)]
mod tests;
