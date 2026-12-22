use std::time::{Instant, SystemTime};

use settings::{Background, Shadow};

use super::*;
use crate::core::{Facts, Os};

/// One notch of the wheel, in logical pixels.
const NOTCH: f32 = 60.0;

struct Run {
    backdrop: Backdrop,
    settings: Settings,
}

impl Run {
    fn new() -> Self {
        Self {
            backdrop: Backdrop::default(),
            settings: Settings::default(),
        }
    }

    /// Handles `event` and applies its edits, as the router does.
    fn handle(&mut self, event: Event) -> Outs {
        let facts = Facts::default();
        let ctx = Ctx {
            now: Instant::now(),
            wall: SystemTime::UNIX_EPOCH,
            settings: &self.settings,
            facts: &facts,
            os: Os::Windows,
        };
        let outs = self.backdrop.handle(event, &ctx);
        for out in &outs {
            if let Out::Save(edit) = out {
                edit.apply(&mut self.settings);
            }
        }
        outs
    }

    /// The look the settings give now.
    fn look(&self) -> Look {
        Look::from(&self.settings.preview)
    }
}

/// A change is saved, then the look it leaves is shown.
fn saved_and_shown(run: &mut Run, event: Event, edit: Edit) {
    let outs = run.handle(event);
    assert_eq!(outs, [Out::Save(edit), Out::Do(Command::Show(run.look()))]);
}

#[test]
fn each_setting_is_saved_and_shown() {
    let mut run = Run::new();
    saved_and_shown(
        &mut run,
        Event::Background(Background::Black),
        Edit::Background(Background::Black),
    );
    assert!(run.look().black);
    saved_and_shown(&mut run, Event::Watermark(false), Edit::Watermark(false));
    assert!(!run.look().watermark);
    saved_and_shown(&mut run, Event::Shadow(Shadow::Ambient), Edit::Shadow(Shadow::Ambient));
    assert!(run.look().shadow && run.look().shadow_ambient);
    saved_and_shown(&mut run, Event::Shadow(Shadow::Off), Edit::Shadow(Shadow::Off));
    assert!(!run.look().shadow && !run.look().shadow_ambient);
    saved_and_shown(
        &mut run,
        Event::Ambient {
            intensity: 30,
            on: true,
        },
        Edit::Ambient {
            intensity: 30,
            on: true,
        },
    );
    assert!(run.look().ambient);
    assert_eq!(run.look().ambient_intensity, 30);
}

#[test]
fn the_wheel_moves_the_light_by_whole_notches_and_turns_it_on() {
    let mut run = Run::new();
    run.handle(Event::Ambient {
        intensity: 50,
        on: false,
    });
    // Half a notch is kept for the next move.
    assert!(run.handle(Event::Wheel(NOTCH / 2.0)).is_empty());
    saved_and_shown(
        &mut run,
        Event::Wheel(NOTCH / 2.0),
        Edit::Ambient {
            intensity: 55,
            on: true,
        },
    );
    // Down two notches, then far down: held at 0.
    saved_and_shown(
        &mut run,
        Event::Wheel(-2.0 * NOTCH),
        Edit::Ambient {
            intensity: 45,
            on: true,
        },
    );
    saved_and_shown(
        &mut run,
        Event::Wheel(-20.0 * NOTCH),
        Edit::Ambient { intensity: 0, on: true },
    );
}

#[test]
fn the_watermark_takes_the_grounds_text_tone() {
    let look = Look {
        black: false,
        watermark: true,
        shadow: true,
        shadow_ambient: false,
        ambient: false,
        ambient_intensity: 50,
    };
    assert_eq!(look.watermark(true), [1.0, 1.0, 1.0, WATERMARK_OPACITY]);
    assert_eq!(look.watermark(false), [0.0, 0.0, 0.0, WATERMARK_OPACITY]);
    let black = Look { black: true, ..look };
    assert_eq!(black.watermark(false), [1.0, 1.0, 1.0, WATERMARK_OPACITY]);
    let off = Look {
        watermark: false,
        ..look
    };
    assert_eq!(off.watermark(true), [0.0; 4]);
}

#[test]
fn the_shadow_is_half_on_the_light_ground_and_none_when_off() {
    let look = Look {
        black: false,
        watermark: true,
        shadow: true,
        shadow_ambient: false,
        ambient: false,
        ambient_intensity: 50,
    };
    assert!((look.shadow_strength(false) - 0.5).abs() < f32::EPSILON);
    assert!((look.shadow_strength(true) - 1.0).abs() < f32::EPSILON);
    assert!((Look { black: true, ..look }.shadow_strength(false) - 1.0).abs() < f32::EPSILON);
    assert!(Look { shadow: false, ..look }.shadow_strength(true).abs() < f32::EPSILON);
}
