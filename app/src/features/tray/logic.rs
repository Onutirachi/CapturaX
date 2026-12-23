//! The tray icon (FR-014a) and what it and the taskbar button show running (recording FR-037,
//! FR-038; direct link FR-037): whether the icon shows (Keep in tray, where the system has a tray)
//! and which activity it shows. The menu's clicks go to the features they ask for.

use platform::tray::Activity;
use platform::tray::TrayEvent;
use settings::Settings;

use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};

/// The tray icon and the activity shown.
#[derive(Debug)]
pub struct Tray {
    /// The system has a tray.
    available: bool,
    /// The icon shows (or is being created).
    shown: bool,
    /// What runs, as the tray and the taskbar button show it.
    activity: Activity,
}

impl Tray {
    /// `available`: the system has a tray.
    pub fn new(available: bool) -> Self {
        Self {
            available,
            shown: false,
            activity: Activity::Idle,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The event loop runs: the icon can be created (the Windows tray needs its message pump).
    Started,
    /// The settings panel's Keep in tray.
    KeepInTrayPicked(bool),
    /// The icon could not be created: closing quits, since nothing would bring the window back.
    CreateFailed,
    /// What runs (a recording, a live) changed, or may have: read from the facts.
    Activity,
    /// The interface language changed: the menu's texts are read again.
    LanguageChanged,
    /// A click on the icon or a menu entry (FR-014a): told to what it asks for.
    Menu(TrayEvent),
    /// The app exits: the icon goes before the instance name is released (quit sequence).
    Exiting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Shows the icon with this activity.
    Create(Activity),
    Remove,
    /// The menu's texts in the language shown.
    Relabel,
    /// The tray's icon and its Record and Live items, and the taskbar button's icon.
    ShowActivity(Activity),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    KeepInTray(bool),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match self {
            Self::KeepInTray(on) => settings.general.keep_in_tray = *on,
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

impl Tray {
    /// Shows or removes the icon to match Keep in tray.
    fn sync(&mut self, keep_in_tray: bool) -> Outs {
        let wanted = self.available && keep_in_tray;
        if wanted == self.shown {
            return Vec::new();
        }
        self.shown = wanted;
        // Keep in tray turned on during a recording or a live shows it.
        vec![Out::Do(if wanted {
            Command::Create(self.activity)
        } else {
            Command::Remove
        })]
    }
}

impl Logic for Tray {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        match event {
            Event::Started => self.sync(ctx.settings.general.keep_in_tray),
            Event::KeepInTrayPicked(on) => {
                let mut outs = vec![Out::Save(Edit::KeepInTray(on))];
                outs.extend(self.sync(on));
                outs
            }
            Event::CreateFailed => {
                self.shown = false;
                Vec::new()
            }
            Event::Activity => {
                let activity = Activity::new(ctx.facts.recording.is_recording(), ctx.facts.live.machine.is_live());
                if activity == self.activity {
                    return Vec::new();
                }
                self.activity = activity;
                vec![Out::Do(Command::ShowActivity(activity))]
            }
            Event::LanguageChanged if self.shown => vec![Out::Do(Command::Relabel)],
            Event::LanguageChanged => Vec::new(),
            Event::Menu(TrayEvent::Open) => vec![Out::Tell(Note::WindowAsked)],
            // The recording's file is finished and the live ended first (recording T020, direct
            // link FR-020).
            Event::Menu(TrayEvent::Quit) => vec![Out::Tell(Note::QuitAsked)],
            // Idle: the window with the Record panel; recording: stop (FR-037).
            Event::Menu(TrayEvent::Record) => vec![Out::Tell(Note::TrayRecordPicked)],
            // Not live: the window with the Stream panel; live: stop (direct link FR-037).
            Event::Menu(TrayEvent::Live) => vec![Out::Tell(Note::TrayLivePicked)],
            Event::Exiting => self.sync(false),
        }
    }

    fn publish(&self, facts: &mut Facts) {
        facts.tray_shown = self.shown;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Instant, SystemTime};

    use super::*;
    use crate::core::Os;

    fn handle(tray: &mut Tray, event: Event, keep_in_tray: bool) -> Outs {
        handle_with(tray, event, keep_in_tray, &Facts::default())
    }

    fn handle_with(tray: &mut Tray, event: Event, keep_in_tray: bool, facts: &Facts) -> Outs {
        let mut settings = Settings::default();
        settings.general.keep_in_tray = keep_in_tray;
        let ctx = Ctx {
            now: Instant::now(),
            wall: SystemTime::now(),
            settings: &settings,
            facts,
            os: Os::Windows,
        };
        tray.handle(event, &ctx)
    }

    /// The facts while a recording runs.
    fn recording() -> Facts {
        let mut facts = Facts::default();
        facts.recording.phase = crate::features::recording::logic::Phase::Recording;
        facts
    }

    fn shown(tray: &Tray) -> bool {
        let mut facts = Facts::default();
        tray.publish(&mut facts);
        facts.tray_shown
    }

    #[test]
    fn the_icon_shows_at_start_with_keep_in_tray() {
        let mut tray = Tray::new(true);
        assert_eq!(
            handle(&mut tray, Event::Started, true),
            [Out::Do(Command::Create(Activity::Idle))]
        );
        assert!(shown(&tray));
        let mut tray = Tray::new(true);
        assert!(handle(&mut tray, Event::Started, false).is_empty());
        assert!(!shown(&tray));
    }

    #[test]
    fn without_a_system_tray_there_is_no_icon() {
        let mut tray = Tray::new(false);
        assert!(handle(&mut tray, Event::Started, true).is_empty());
        assert_eq!(
            handle(&mut tray, Event::KeepInTrayPicked(true), false),
            [Out::Save(Edit::KeepInTray(true))]
        );
        assert!(!shown(&tray));
    }

    #[test]
    fn keep_in_tray_is_saved_and_adds_or_removes_the_icon_with_the_activity() {
        let mut tray = Tray::new(true);
        handle(&mut tray, Event::Started, false);
        // A recording runs before the icon is turned on: the icon shows it.
        assert_eq!(
            handle_with(&mut tray, Event::Activity, false, &recording()),
            [Out::Do(Command::ShowActivity(Activity::Recording))]
        );
        assert_eq!(
            handle(&mut tray, Event::KeepInTrayPicked(true), false),
            [
                Out::Save(Edit::KeepInTray(true)),
                Out::Do(Command::Create(Activity::Recording))
            ]
        );
        assert_eq!(
            handle(&mut tray, Event::KeepInTrayPicked(false), true),
            [Out::Save(Edit::KeepInTray(false)), Out::Do(Command::Remove)]
        );
        assert!(!shown(&tray));
    }

    #[test]
    fn a_failed_icon_counts_as_none() {
        let mut tray = Tray::new(true);
        handle(&mut tray, Event::Started, true);
        assert!(handle(&mut tray, Event::CreateFailed, true).is_empty());
        assert!(!shown(&tray));
        // Turned on again: tried again.
        handle(&mut tray, Event::KeepInTrayPicked(false), true);
        assert_eq!(
            handle(&mut tray, Event::KeepInTrayPicked(true), false),
            [
                Out::Save(Edit::KeepInTray(true)),
                Out::Do(Command::Create(Activity::Idle))
            ]
        );
    }

    #[test]
    fn the_activity_is_shown_when_it_changes() {
        let mut tray = Tray::new(true);
        assert!(handle(&mut tray, Event::Activity, true).is_empty());
        assert_eq!(
            handle_with(&mut tray, Event::Activity, true, &recording()),
            [Out::Do(Command::ShowActivity(Activity::Recording))]
        );
        assert!(handle_with(&mut tray, Event::Activity, true, &recording()).is_empty());
        assert_eq!(
            handle(&mut tray, Event::Activity, true),
            [Out::Do(Command::ShowActivity(Activity::Idle))]
        );
    }

    #[test]
    fn a_language_change_relabels_a_shown_icon() {
        let mut tray = Tray::new(true);
        assert!(handle(&mut tray, Event::LanguageChanged, true).is_empty());
        handle(&mut tray, Event::Started, true);
        assert_eq!(
            handle(&mut tray, Event::LanguageChanged, true),
            [Out::Do(Command::Relabel)]
        );
    }

    #[test]
    fn the_menu_is_told_to_what_it_asks_for() {
        let mut tray = Tray::new(true);
        let mut told = |event| handle(&mut tray, Event::Menu(event), true);
        assert_eq!(told(TrayEvent::Open), [Out::Tell(Note::WindowAsked)]);
        assert_eq!(told(TrayEvent::Quit), [Out::Tell(Note::QuitAsked)]);
        assert_eq!(told(TrayEvent::Record), [Out::Tell(Note::TrayRecordPicked)]);
        assert_eq!(told(TrayEvent::Live), [Out::Tell(Note::TrayLivePicked)]);
    }

    #[test]
    fn exiting_removes_the_icon() {
        let mut tray = Tray::new(true);
        assert!(handle(&mut tray, Event::Exiting, true).is_empty());
        handle(&mut tray, Event::Started, true);
        assert_eq!(handle(&mut tray, Event::Exiting, true), [Out::Do(Command::Remove)]);
        assert!(!shown(&tray));
    }

    #[test]
    fn the_edit_writes_keep_in_tray() {
        let mut settings = Settings::default();
        Edit::KeepInTray(true).apply(&mut settings);
        assert!(settings.general.keep_in_tray);
        Edit::KeepInTray(false).apply(&mut settings);
        assert!(!settings.general.keep_in_tray);
    }
}
