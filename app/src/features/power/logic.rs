//! The screens kept on (device preview FR-035; hardening FR-011; code structure research R9): one
//! rule, the union of the two the app had. The screens stay on, and the system does not sleep,
//! while a recording or a live runs or a device plays in a window in sight; while the preview
//! plays, or a recording or a live runs, with the window in sight, its own surface holds them on too
//! (Wayland's idle inhibitor: the only way some desktops offer, compatibility FR-029).

use std::time::{Duration, Instant};

use crate::core::{Ctx, Facts, Logic, NoEdit, Out};
use crate::features::preview::logic::PreviewState;

/// How often the rule reads again what it may not hear change: the window minimized with no window
/// event (X11), a viewed device's video.
pub const CHECK: Duration = Duration::from_secs(1);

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
    let surface = seen.window_shown && (seen.shown_plays || seen.recording || seen.live);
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

/// What the rule reads now: the window in sight, the preview playing, what the video area shows (a
/// viewed recording's or live's device included, not a screen or window, which is this PC's own),
/// a recording, a live.
pub fn seen(window_shown: bool, facts: &Facts) -> Seen {
    let preview = &facts.preview;
    let playing = preview.state() == PreviewState::Playing;
    Seen {
        window_shown,
        preview_plays: playing && !preview.hidden() && !preview.preview_hidden(),
        shown_plays: match facts.view.viewing {
            Some(_) => facts.view.device_plays,
            None => playing,
        },
        recording: facts.recording.is_recording(),
        live: facts.live.machine.is_live(),
    }
}

/// The hold in force and the next check.
#[derive(Debug, Default)]
pub struct Power {
    held: Option<Want>,
    next: Option<Instant>,
}

impl Power {
    /// The first check at `now`, as the app starts.
    pub fn new(now: Instant) -> Self {
        Self {
            held: None,
            next: Some(now),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// What the rule reads changed, or may have: the window came on screen, went to the tray or
    /// went, the video area's state message was shown.
    Check,
    /// [`CHECK`] passed: the rule reads again.
    Tick,
    /// The app exits: the hold goes before the window.
    Exiting,
}

/// A power event with whether the window is in sight, read as it is handled (the system may
/// minimize it without a window event).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Input {
    pub event: Event,
    pub window_shown: bool,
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
    type Event = Input;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, input: Input, ctx: &Ctx) -> Outs {
        match input.event {
            Event::Check => self.apply(want(seen(input.window_shown, ctx.facts))),
            Event::Tick => {
                self.next = Some(ctx.now + CHECK);
                self.apply(want(seen(input.window_shown, ctx.facts)))
            }
            Event::Exiting => {
                self.next = None;
                self.apply(None)
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        self.next
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use settings::Settings;

    use super::*;
    use crate::core::Os;
    use crate::features::recording::logic::Phase;

    fn handle_at(power: &mut Power, event: Event, window_shown: bool, facts: &Facts, now: Instant) -> Outs {
        let settings = Settings::default();
        let ctx = Ctx {
            now,
            wall: SystemTime::now(),
            settings: &settings,
            facts,
            os: Os::Linux,
        };
        power.handle(Input { event, window_shown }, &ctx)
    }

    fn handle(power: &mut Power, event: Event, window_shown: bool, facts: &Facts) -> Outs {
        handle_at(power, event, window_shown, facts, Instant::now())
    }

    fn recording() -> Facts {
        let mut facts = Facts::default();
        facts.recording.phase = Phase::Recording;
        facts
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
        // A recording or a live of a screen, no device playing: Sway offers no other way (compatibility FR-029).
        for runs in [
            Seen {
                recording: true,
                ..SHOWN
            },
            Seen { live: true, ..SHOWN },
        ] {
            assert!(want(runs).unwrap().surface);
            assert!(
                !want(Seen {
                    window_shown: false,
                    ..runs
                })
                .unwrap()
                .surface
            );
        }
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
            power.apply(want(plays)),
            [Out::Do(Command::Hold("preview")), Out::Do(Command::Surface(true))]
        );
        assert!(power.apply(want(plays)).is_empty());
        // A recording starts: a new hold with its reason; the surface is held again on it.
        let recording = Seen {
            recording: true,
            ..plays
        };
        assert_eq!(
            power.apply(want(recording)),
            [Out::Do(Command::Hold("recording")), Out::Do(Command::Surface(true))]
        );
        // The window minimized during the recording: only the surface goes.
        let minimized = Seen {
            window_shown: false,
            ..recording
        };
        assert_eq!(power.apply(want(minimized)), [Out::Do(Command::Surface(false))]);
        assert_eq!(power.apply(want(Seen::default())), [Out::Do(Command::Release)]);
        assert!(power.apply(want(Seen::default())).is_empty());
    }

    #[test]
    fn the_rule_reads_the_window_and_the_facts() {
        let facts = recording();
        assert_eq!(
            seen(true, &facts),
            Seen {
                recording: true,
                ..SHOWN
            }
        );
        // A viewed device plays: what the video area shows plays, though the preview does not.
        let mut facts = Facts::default();
        facts.view.viewing = Some(crate::services::screens::Consumer::Recording);
        facts.view.device_plays = true;
        assert_eq!(
            seen(false, &facts),
            Seen {
                shown_plays: true,
                ..Seen::default()
            }
        );
        assert_eq!(seen(true, &Facts::default()), SHOWN);
    }

    #[test]
    fn a_check_holds_and_releases_by_what_it_reads() {
        let mut power = Power::default();
        assert_eq!(
            handle(&mut power, Event::Check, false, &recording()),
            [Out::Do(Command::Hold("recording"))]
        );
        assert_eq!(
            handle(&mut power, Event::Check, true, &recording()),
            [Out::Do(Command::Surface(true))]
        );
        assert_eq!(
            handle(&mut power, Event::Check, true, &Facts::default()),
            [Out::Do(Command::Release)]
        );
    }

    #[test]
    fn the_rule_reads_again_every_second_from_the_start() {
        let start = Instant::now();
        let mut power = Power::new(start);
        assert_eq!(power.next_wake(), Some(start));
        assert_eq!(
            handle_at(&mut power, Event::Tick, true, &recording(), start),
            [Out::Do(Command::Hold("recording")), Out::Do(Command::Surface(true))]
        );
        assert_eq!(power.next_wake(), Some(start + CHECK));
        // A check between ticks keeps the next one.
        handle_at(&mut power, Event::Check, true, &recording(), start);
        assert_eq!(power.next_wake(), Some(start + CHECK));
    }

    #[test]
    fn exiting_releases_the_hold() {
        let mut power = Power::new(Instant::now());
        assert!(handle(&mut power, Event::Exiting, true, &Facts::default()).is_empty());
        assert_eq!(power.next_wake(), None);
        handle(&mut power, Event::Check, false, &recording());
        assert_eq!(
            handle(&mut power, Event::Exiting, true, &recording()),
            [Out::Do(Command::Release)]
        );
    }
}
