use std::time::{Duration, Instant, SystemTime};

use settings::{Arrangement, BubbleKind, FpsDisplay, LatencyDisplay, ModeDisplay, RecordingDisplay, Settings};

use super::*;
use crate::core::{Facts, Os};
use crate::render::FADE;

/// 1080p60 as a device reports it.
fn full_hd() -> capture::Mode {
    capture::Mode {
        width: 1920,
        height: 1080,
        fps: (60, 1),
        format: capture::mode::Format::Nv12,
        manual_only: false,
    }
}

fn card() -> Option<Shown> {
    Some(Shown {
        name: "Live Gamer Ultra".into(),
        mode: full_hd(),
    })
}

/// A second with frames: 60 presented, a 2.2 ms median.
const SECOND: Summary = Summary {
    presented: 60,
    latency_ms: Some(2.2),
};

struct Run {
    bubbles: Bubbles,
    settings: Settings,
    facts: Facts,
    os: Os,
    now: Instant,
}

impl Run {
    fn new() -> Self {
        Self {
            bubbles: Bubbles::default(),
            settings: Settings::default(),
            facts: Facts::default(),
            os: Os::Windows,
            now: Instant::now(),
        }
    }

    /// Handles `event` and applies its edits, as the router does.
    fn handle(&mut self, event: Event) -> Outs {
        let ctx = Ctx {
            now: self.now,
            wall: SystemTime::now(),
            settings: &self.settings,
            facts: &self.facts,
            os: self.os,
        };
        let outs = self.bubbles.handle(event, &ctx);
        for out in &outs {
            if let Out::Save(edit) = out {
                edit.apply(&mut self.settings);
            }
        }
        outs
    }

    /// What `Show` shows for `shown`.
    fn show(&mut self, shown: Option<Shown>) -> Info {
        // The view publishes a viewed source as it does the preview's playing device.
        self.facts.view = crate::features::view::logic::Published {
            viewing: shown.is_some().then_some(crate::services::screens::Consumer::Recording),
            shown,
            device_plays: false,
        };
        match self.handle(Event::Show).as_slice() {
            [Out::Do(Command::Show(info))] => info.clone(),
            outs => panic!("{outs:?}"),
        }
    }

    /// A device plays and its fade-in ended: the bubbles wait only for a second with frames.
    fn faded_in(&mut self) {
        self.handle(Event::PreviewState { plays: true });
        self.now += FADE;
        assert_eq!(self.handle(Event::Tick), [Out::Tell(Note::InfoDue)]);
    }
}

#[test]
fn the_bubbles_wait_for_the_fade_in_and_the_first_second_then_show_together() {
    let mut run = Run::new();
    assert_eq!(run.bubbles.next_wake(), None);
    run.handle(Event::PreviewState { plays: true });
    assert_eq!(run.bubbles.next_wake(), Some(run.now + FADE));
    // During the fade-in, with or without a second.
    assert_eq!(run.show(card()), Info::default());
    assert_eq!(run.handle(Event::Second(SECOND)), [Out::Tell(Note::InfoDue)]);
    assert_eq!(run.show(card()), Info::default());
    // A tick before its time does nothing.
    run.now += FADE / 2;
    assert!(run.handle(Event::Tick).is_empty());
    run.now += FADE / 2;
    assert_eq!(run.handle(Event::Tick), [Out::Tell(Note::InfoDue)]);
    assert_eq!(run.bubbles.next_wake(), None);
    // All four at once.
    let info = run.show(card());
    assert_eq!(info.name, "Live Gamer Ultra");
    assert_eq!(info.size, "1920 × 1080");
    assert_eq!(
        info.tag,
        Some(Tag::Named {
            name: "Full HD".into(),
            family: "16:9".into()
        })
    );
    assert_eq!(info.aspect, "16:9");
    assert_eq!(info.fps, "60 / 60 FPS");
    assert!(!info.latency.is_empty());
    assert!(info.parts.is_some());
}

#[test]
fn after_the_fade_in_the_bubbles_wait_for_a_second_with_frames() {
    let mut run = Run::new();
    run.faded_in();
    let empty = Summary::EMPTY;
    run.handle(Event::Second(empty));
    assert_eq!(run.show(card()), Info::default());
    run.handle(Event::Second(SECOND));
    assert_eq!(run.show(card()).name, "Live Gamer Ultra");
    // Shown once, they stay through a second without frames, without frame rate and latency.
    run.handle(Event::Second(empty));
    let info = run.show(card());
    assert_eq!(
        (info.name.as_str(), info.size.as_str()),
        ("Live Gamer Ultra", "1920 × 1080")
    );
    assert_eq!((info.fps.as_str(), info.latency.as_str(), info.parts), ("", "", None));
}

#[test]
fn nothing_shown_hides_the_bubbles_and_they_come_back_with_their_source() {
    let mut run = Run::new();
    run.faded_in();
    run.handle(Event::Second(SECOND));
    assert_eq!(run.show(None), Info::default());
    // Ready stays for the same source.
    assert_eq!(run.show(card()).name, "Live Gamer Ultra");
}

#[test]
fn a_new_source_waits_for_its_own_first_second() {
    let mut run = Run::new();
    run.faded_in();
    run.handle(Event::Second(SECOND));
    assert_ne!(run.show(card()), Info::default());
    assert!(run.handle(Event::NewSource).is_empty());
    assert_eq!(run.show(card()), Info::default());
    run.handle(Event::Second(SECOND));
    assert_ne!(run.show(card()), Info::default());
}

#[test]
fn a_state_that_does_not_play_ends_the_wait() {
    let mut run = Run::new();
    run.handle(Event::PreviewState { plays: true });
    assert!(run.handle(Event::PreviewState { plays: false }).is_empty());
    assert_eq!(run.bubbles.next_wake(), None);
    run.handle(Event::Second(SECOND));
    assert_eq!(run.show(card()).name, "Live Gamer Ultra");
}

#[test]
fn a_size_below_every_standard_is_custom() {
    let mut run = Run::new();
    run.faded_in();
    run.handle(Event::Second(SECOND));
    let odd = Shown {
        name: "LG ULTRAGEAR".into(),
        mode: capture::Mode {
            width: 160,
            height: 90,
            ..full_hd()
        },
    };
    assert_eq!(run.show(Some(odd)).tag, Some(Tag::Custom));
}

#[test]
fn the_latency_estimate_reads_the_system_and_the_window_s_monitor() {
    let mut run = Run::new();
    run.faded_in();
    run.handle(Event::Second(SECOND));
    run.settings.overlay.latency = LatencyDisplay::MeasuredEstimated;
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    let measured = Duration::from_secs_f64(2.2 / 1e3);
    let expected = |os, refresh| {
        let estimated = latency::estimate(os, frame, refresh, false, latency::calibration(os));
        latency::latency_text(LatencyDisplay::MeasuredEstimated, measured, estimated)
    };
    // Unknown monitor: 60 Hz.
    assert_eq!(run.show(card()).latency, expected(Os::Windows, frame));
    let refresh = Duration::from_secs_f64(1.0 / 144.0);
    run.facts.monitor_refresh = Some(refresh);
    assert_eq!(run.show(card()).latency, expected(Os::Windows, refresh));
    run.os = Os::Linux;
    let linux = run.show(card());
    assert_eq!(linux.latency, expected(Os::Linux, refresh));
    assert_ne!(linux.latency, expected(Os::Windows, refresh));
}

#[test]
fn a_picked_display_is_saved_and_shown() {
    let mut run = Run::new();
    assert_eq!(
        run.handle(Event::LatencyPicked(LatencyDisplay::Total)),
        [
            Out::Save(Edit::Latency(LatencyDisplay::Total)),
            Out::Tell(Note::InfoDue)
        ]
    );
    assert_eq!(
        run.handle(Event::FpsPicked(FpsDisplay::Nominal)),
        [Out::Save(Edit::Fps(FpsDisplay::Nominal)), Out::Tell(Note::InfoDue)]
    );
    // The mode bubble shows its tags itself.
    assert_eq!(
        run.handle(Event::ModePicked(ModeDisplay::Size)),
        [Out::Save(Edit::Mode(ModeDisplay::Size))]
    );
    let overlay = &run.settings.overlay;
    assert_eq!(
        (overlay.latency, overlay.fps, overlay.mode),
        (LatencyDisplay::Total, FpsDisplay::Nominal, ModeDisplay::Size)
    );
    // The fps text follows the saved display.
    run.faded_in();
    run.handle(Event::Second(SECOND));
    assert_eq!(run.show(card()).fps, "60 FPS");
}

#[test]
fn pins_and_moves_are_saved_and_shown() {
    let mut run = Run::new();
    let mut expected = Arrangement::default();
    arrangement::toggle_pin(&mut expected, BubbleKind::Fps);
    assert_eq!(
        run.handle(Event::PinToggled(BubbleKind::Fps)),
        [
            Out::Save(Edit::Arrangement(expected.clone())),
            Out::Do(Command::ShowArrangement(expected.clone()))
        ]
    );
    arrangement::move_to(&mut expected, BubbleKind::Latency, 0, 0);
    assert_eq!(
        run.handle(Event::Moved {
            kind: BubbleKind::Latency,
            corner: 0,
            index: 0
        }),
        [
            Out::Save(Edit::Arrangement(expected.clone())),
            Out::Do(Command::ShowArrangement(expected.clone()))
        ]
    );
    assert_eq!(run.settings.overlay.bubbles, expected);
}

#[test]
fn reset_returns_the_bubbles_to_the_defaults_and_keeps_the_display_choices() {
    let mut run = Run::new();
    run.handle(Event::LatencyPicked(LatencyDisplay::Total));
    run.handle(Event::ModePicked(ModeDisplay::Size));
    run.settings.overlay.recording = RecordingDisplay::Time;
    run.handle(Event::Moved {
        kind: BubbleKind::Recording,
        corner: 0,
        index: 0,
    });
    run.handle(Event::PinToggled(BubbleKind::Fps));
    let before = run.settings.overlay.clone();
    assert_eq!(
        run.handle(Event::Reset),
        [
            Out::Save(Edit::Arrangement(Arrangement::default())),
            Out::Do(Command::ShowArrangement(Arrangement::default()))
        ]
    );
    let overlay = &run.settings.overlay;
    assert_eq!(overlay.bubbles, Arrangement::default());
    assert_eq!(
        (
            overlay.latency,
            overlay.fps,
            overlay.mode,
            overlay.recording,
            overlay.live
        ),
        (before.latency, before.fps, before.mode, before.recording, before.live)
    );
}
