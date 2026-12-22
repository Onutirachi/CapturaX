//! The screens kept on (device preview FR-035; hardening FR-011; code structure research R9): one
//! rule, the union of the two the app had. The screens stay on, and the system does not sleep,
//! while a recording or a live runs or a device plays in a window in sight; while the preview
//! plays in sight the window's own surface holds them on too (Wayland's idle inhibitor).

use crate::core::{Ctx, Logic, NoEdit, Out};

/// What the rule reads, as the app sees it now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen {
    /// The window is open, visible and not minimized (where the system says).
    pub window_shown: bool,
    /// The preview plays its device, neither hidden by the user nor with the window.
    pub preview_plays: bool,
    /// What the video area shows plays: the preview's device, or the device of the recording or
    /// live viewed in the preview.
    pub shown_plays: bool,
    pub recording: bool,
    pub live: bool,
}

/// Why the screens are kept on, as the system lists it; and whether the window's surface holds
/// them on too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Want {
    pub reason: &'static str,
    pub surface: bool,
}

/// The rule: a recording or a live runs, or a device plays in a window in sight.
pub fn want(seen: Seen) -> Option<Want> {
    let surface = seen.window_shown && seen.shown_plays;
    let reason = if seen.recording {
        "recording"
    } else if seen.live {
        "live"
    } else if (seen.window_shown && seen.preview_plays) || surface {
        "preview"
    } else {
        return None;
    };
    Some(Want { reason, surface })
}

/// The hold in force.
#[derive(Debug, Default)]
pub struct Power {
    held: Option<Want>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// What the rule reads changed, or may have.
    Seen(Seen),
    /// The app exits: the hold goes before the window.
    Exiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// A new hold with this reason, replacing the one in force.
    Hold(&'static str),
    /// The window's surface holds the screens on too, or no longer.
    Surface(bool),
    /// The system's idle rules again.
    Release,
}

type Outs = Vec<Out<Command, NoEdit>>;

impl Power {
    fn apply(&mut self, wanted: Option<Want>) -> Outs {
        let before = std::mem::replace(&mut self.held, wanted);
        match (before, wanted) {
            (None, None) => Vec::new(),
            (Some(_), None) => vec![Out::Do(Command::Release)],
            (before, Some(want)) => {
                let mut outs = Vec::new();
                let surface = match before {
                    Some(held) if held.reason == want.reason => held.surface,
                    _ => {
                        outs.push(Out::Do(Command::Hold(want.reason)));
                        false
                    }
                };
                if surface != want.surface {
                    outs.push(Out::Do(Command::Surface(want.surface)));
                }
                outs
            }
        }
    }
}

impl Logic for Power {
    type Event = Event;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, event: Event, _ctx: &Ctx) -> Outs {
        match event {
            Event::Seen(seen) => self.apply(want(seen)),
            Event::Exiting => self.apply(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Instant, SystemTime};

    use settings::Settings;

    use super::*;
    use crate::core::{Facts, Os};

    fn handle(power: &mut Power, event: Event) -> Outs {
        let settings = Settings::default();
        let facts = Facts::default();
        let ctx = Ctx {
            now: Instant::now(),
            wall: SystemTime::now(),
            settings: &settings,
            facts: &facts,
            os: Os::Linux,
        };
        power.handle(event, &ctx)
    }

    const SHOWN: Seen = Seen {
        window_shown: true,
        preview_plays: false,
        shown_plays: false,
        recording: false,
        live: false,
    };

    fn reason(seen: Seen) -> Option<&'static str> {
        want(seen).map(|w| w.reason)
    }

    /// The first old rule (hardening FR-011): a recording, a live, or a device playing in a
    /// visible preview, in that order of reasons.
    #[test]
    fn the_hold_rule_holds_for_a_recording_a_live_or_a_preview_in_sight() {
        assert_eq!(reason(Seen::default()), None);
        assert_eq!(reason(SHOWN), None);
        let previewing = Seen {
            preview_plays: true,
            ..SHOWN
        };
        assert_eq!(reason(previewing), Some("preview"));
        // A preview hidden with the window, or minimized, does not count.
        assert_eq!(
            reason(Seen {
                window_shown: false,
                ..previewing
            }),
            None
        );
        let recording = Seen {
            recording: true,
            ..Seen::default()
        };
        assert_eq!(reason(recording), Some("recording"));
        assert_eq!(
            reason(Seen {
                preview_plays: true,
                ..Seen {
                    recording: true,
                    ..SHOWN
                }
            }),
            Some("recording")
        );
        assert_eq!(
            reason(Seen {
                live: true,
                ..Seen::default()
            }),
            Some("live")
        );
        assert_eq!(
            reason(Seen {
                live: true,
                ..recording
            }),
            Some("recording")
        );
    }

    /// The second old rule (device preview FR-035): what the video area shows plays in a window in
    /// sight, a viewed recording's or live's device included; that also holds the window's surface.
    #[test]
    fn the_surface_rule_holds_while_what_shows_plays_in_sight() {
        let plays = Seen {
            shown_plays: true,
            ..SHOWN
        };
        assert_eq!(
            want(plays),
            Some(Want {
                reason: "preview",
                surface: true
            })
        );
        assert_eq!(
            want(Seen {
                window_shown: false,
                ..plays
            }),
            None
        );
        // Viewing the recording's device: the recording's reason, the surface too.
        assert_eq!(
            want(Seen {
                recording: true,
                ..plays
            }),
            Some(Want {
                reason: "recording",
                surface: true
            })
        );
        // The preview playing but its area showing a viewed source that does not play.
        assert_eq!(
            want(Seen {
                preview_plays: true,
                ..SHOWN
            }),
            Some(Want {
                reason: "preview",
                surface: false
            })
        );
    }

    #[test]
    fn a_hold_starts_changes_its_reason_and_ends() {
        let mut power = Power::default();
        let plays = Seen {
            preview_plays: true,
            shown_plays: true,
            ..SHOWN
        };
        assert_eq!(
            handle(&mut power, Event::Seen(plays)),
            [Out::Do(Command::Hold("preview")), Out::Do(Command::Surface(true))]
        );
        assert!(handle(&mut power, Event::Seen(plays)).is_empty());
        // A recording starts: a new hold with its reason; the surface is held again on it.
        let recording = Seen {
            recording: true,
            ..plays
        };
        assert_eq!(
            handle(&mut power, Event::Seen(recording)),
            [Out::Do(Command::Hold("recording")), Out::Do(Command::Surface(true))]
        );
        // The window minimized during the recording: only the surface goes.
        let minimized = Seen {
            window_shown: false,
            ..recording
        };
        assert_eq!(
            handle(&mut power, Event::Seen(minimized)),
            [Out::Do(Command::Surface(false))]
        );
        assert_eq!(
            handle(&mut power, Event::Seen(Seen::default())),
            [Out::Do(Command::Release)]
        );
        assert!(handle(&mut power, Event::Seen(Seen::default())).is_empty());
    }

    #[test]
    fn exiting_releases_the_hold() {
        let mut power = Power::default();
        assert!(handle(&mut power, Event::Exiting).is_empty());
        handle(
            &mut power,
            Event::Seen(Seen {
                live: true,
                ..Seen::default()
            }),
        );
        assert_eq!(handle(&mut power, Event::Exiting), [Out::Do(Command::Release)]);
    }
}
