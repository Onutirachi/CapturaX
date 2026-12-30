//! The notices (code structure data-model.md "Feature").
//!
//! The settings notices' queue (app shell FR-034, here FR-033; data-model.md "State message and
//! notice"): one notice shown at a time in the notice balloon, in the corner of the Notification
//! position setting, the rest waiting; each id is shown at most once per run.
//!
//! And the event notices (device preview FR-027, screenshot FR-008, research R13; recording
//! FR-032): one at a time, the latest replacing the one shown, in the event notice balloon while
//! the window has the focus, else as a system notification. Other features send one with
//! [`Note::ShowNotice`](crate::core::Note::ShowNotice).

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use record::pipeline::RecordError;

use crate::core::{Ctx, Logic, NoEdit, Note, Out};
use crate::panels::quality::Reduced;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Info,
    Warning,
}

/// A settings notice; its title and text are read from the catalog when shown, again after a
/// language change (FR-022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// `settings-fallback` (FR-027): the app's folder is read-only, settings go to this folder.
    Fallback(String),
    /// `settings-not-kept` (FR-028): no folder is writable, settings live in memory.
    NotKept,
    /// `settings-held` (source fixes FR-005): the file cannot be read; defaults are in use and
    /// nothing is written in this session.
    Held,
    /// `settings-damaged` (FR-030): defaults are in use; the damaged file was kept under this name
    /// (beside the settings file).
    Damaged(String),
}

impl Notice {
    /// Identifier, for example `settings-damaged`.
    pub fn id(&self) -> &'static str {
        match self {
            Self::Fallback(_) => "settings-fallback",
            Self::NotKept => "settings-not-kept",
            Self::Held => "settings-held",
            Self::Damaged(_) => "settings-damaged",
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Fallback(_) => Kind::Info,
            Self::NotKept | Self::Held | Self::Damaged(_) => Kind::Warning,
        }
    }
}

/// `settings-fallback`: settings go to `folder`.
pub fn settings_fallback(folder: &Path) -> Notice {
    Notice::Fallback(folder.display().to_string())
}

/// `settings-not-kept`.
pub fn settings_not_kept() -> Notice {
    Notice::NotKept
}

/// `settings-held`.
pub fn settings_held() -> Notice {
    Notice::Held
}

/// `settings-damaged`: the damaged file was kept as `kept_as`.
pub fn settings_damaged(kept_as: &Path) -> Notice {
    Notice::Damaged(kept_as.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

/// The settings notices: the one shown and the ones waiting.
#[derive(Debug, Default)]
pub struct Queue {
    seen: HashSet<&'static str>,
    current: Option<Notice>,
    waiting: VecDeque<Notice>,
}

impl Queue {
    /// Queues a notice; false if its id was already queued or shown in this run.
    pub fn push(&mut self, notice: Notice) -> bool {
        if !self.seen.insert(notice.id()) {
            return false;
        }
        if self.current.is_none() {
            self.current = Some(notice);
        } else {
            self.waiting.push_back(notice);
        }
        true
    }

    /// The notice on screen.
    pub fn current(&self) -> Option<&Notice> {
        self.current.as_ref()
    }

    /// Closes the notice on screen; the next one waiting, if any, takes its place.
    pub fn dismiss(&mut self) {
        self.current = self.waiting.pop_front();
    }
}

/// The notices: the settings notices' queue, the event notice shown in the app, and where the
/// next one goes.
#[derive(Debug, Default)]
pub struct Notices {
    queue: Queue,
    /// The last event notice shown in the app, its text redone on a language switch.
    shown: Option<EventNotice>,
    /// Counts the event notices shown in the app, so the same one twice still shows again.
    serial: i32,
    /// A live that ended unseen.
    unseen: UnseenEnd,
    /// The window is open and has the keyboard focus: event notices show in the app, else as
    /// system notifications (FR-027).
    focused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A settings notice to queue.
    Settings(Notice),
    /// The settings notice's close button.
    Dismiss,
    /// An event notice to show.
    Show(EventNotice),
    /// The window got or lost the keyboard focus (lost too when it is destroyed).
    Focus(bool),
    /// A live started: the end of an earlier one is old news.
    LiveStarted,
    /// A live ended by itself (direct link FR-033).
    LiveEnded(crate::features::live::logic::Reason),
    /// The interface language changed: the notices on screen are read again.
    LanguageChanged,
    /// An event notice's button (device FR-027, screenshot FR-008), in the app's balloon or on a
    /// system notification (`system`), which also brings the window back: the action's tag
    /// ([`NoticeAction`]).
    Action { tag: String, system: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// The settings notice balloon: this notice, or hidden.
    ShowSettings(Option<Notice>),
    /// The event notice balloon in the app, with its serial.
    ShowInApp(EventNotice, i32),
    /// A system notification.
    ShowSystem(EventNotice),
    /// The event notice balloon's texts in the language shown.
    Retext(EventNotice),
    /// The file manager on this file, selected (screenshot FR-009).
    ShowFile(PathBuf),
}

type Outs = Vec<Out<Command, NoEdit>>;

impl Notices {
    fn show(&mut self, notice: EventNotice) -> Outs {
        if self.focused {
            self.serial += 1;
            self.shown = Some(notice.clone());
            vec![Out::Do(Command::ShowInApp(notice, self.serial))]
        } else {
            vec![Out::Do(Command::ShowSystem(notice))]
        }
    }
}

impl Logic for Notices {
    type Event = Event;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, event: Event, _ctx: &Ctx) -> Outs {
        match event {
            Event::Settings(notice) => {
                if self.queue.push(notice) {
                    vec![Out::Do(Command::ShowSettings(self.queue.current().cloned()))]
                } else {
                    Vec::new()
                }
            }
            Event::Dismiss => {
                self.queue.dismiss();
                vec![Out::Do(Command::ShowSettings(self.queue.current().cloned()))]
            }
            Event::Show(notice) => self.show(notice),
            Event::Focus(focused) => {
                self.focused = focused;
                // A live that ended unseen shows once the window has the focus again.
                match focused.then(|| self.unseen.focused()).flatten() {
                    Some(reason) => self.show(EventNotice::LiveEnded(reason)),
                    None => Vec::new(),
                }
            }
            Event::LiveStarted => {
                self.unseen.started();
                Vec::new()
            }
            Event::LiveEnded(reason) => {
                self.unseen.ended(reason, self.focused);
                self.show(EventNotice::LiveEnded(reason))
            }
            Event::LanguageChanged => {
                let mut outs = vec![Out::Do(Command::ShowSettings(self.queue.current().cloned()))];
                outs.extend(self.shown.clone().map(|notice| Out::Do(Command::Retext(notice))));
                outs
            }
            Event::Action { tag, system } => action(NoticeAction::from_tag(&tag), system),
        }
    }
}

/// What an event notice's button does: the file shown, or the action told to the feature it asks
/// for; a system notification's button brings the window back first, except for **Try again**,
/// which starts as the hotkey does and leaves the window as it is (recording FR-035b, direct link
/// FR-033). **Open** chooses the device before the window shows: while hidden, the preview opens it
/// when shown.
fn action(action: NoticeAction, system: bool) -> Outs {
    let shown = Out::Tell(Note::WindowAsked);
    let told = |action| Out::Tell(Note::NoticeActed(action));
    match action {
        NoticeAction::Show(path) => vec![Out::Do(Command::ShowFile(path))],
        NoticeAction::RetryRecording | NoticeAction::RetryLive => vec![told(action)],
        NoticeAction::Open(_) => [Some(told(action)), system.then_some(shown)]
            .into_iter()
            .flatten()
            .collect(),
        _ => [system.then_some(shown), Some(told(action))]
            .into_iter()
            .flatten()
            .collect(),
    }
}

/// An event notice (research R13), kept to redo its text in another language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventNotice {
    /// A device joined or left (device preview FR-027).
    Device {
        kind: crate::features::preview::logic::NoticeKind,
        device: String,
        /// The device's name as the menu shows it.
        name: String,
        /// It offers **Open**.
        open: bool,
    },
    /// Screenshot FR-008: saved and copied.
    Saved(PathBuf),
    SavedNotCopied(PathBuf),
    CopiedNotSaved(Reason),
    Failed(Reason),
    /// Recording FR-032: the file is saved, with why it ended by itself and how long its source
    /// was missing.
    RecordingSaved(crate::features::recording::logic::Saved),
    /// Recording edge cases: Start was refused.
    RecordingRefused(crate::features::recording::logic::Refusal),
    /// The recording's pipeline did not start (FR-025 edge case).
    RecordingNotStarted(record::pipeline::RecordError),
    /// A recording or a live not started from its panel makes a smaller video than chosen
    /// (compatibility FR-002a).
    RecordingReduced(Reduced),
    LiveReduced(Reduced),
    /// A recording or a live asks for more frames than its capture gives (compatibility FR-005a).
    RecordingCapped,
    LiveCapped,
    /// A recording or a live loses frames: its encoder does not keep up (compatibility FR-008).
    RecordingOverloaded,
    LiveOverloaded,
    /// The recording screenshot's key while nothing records (FR-036).
    NotRecording,
    /// The live screenshot's key while no live runs (direct link FR-036).
    NotLive,
    /// Direct link FR-033: Go live did not start a live; `port` is the start's, for "Port <n>
    /// unavailable.".
    LiveRefused {
        refusal: crate::features::live::logic::Refusal,
        port: u16,
    },
    /// Direct link FR-033: the live ended by itself.
    LiveEnded(crate::features::live::logic::Reason),
}

/// A live that ended by itself while the window had no focus (direct link FR-033): its system
/// notification is easy to miss, so the app shows it too, once, when the window gets focus.
#[derive(Debug, Default)]
pub struct UnseenEnd(Option<crate::features::live::logic::Reason>);

impl UnseenEnd {
    /// A live ended by itself.
    pub fn ended(&mut self, reason: crate::features::live::logic::Reason, focused: bool) {
        self.0 = (!focused).then_some(reason);
    }

    /// Another live starts: the end is old news.
    pub fn started(&mut self) {
        self.0 = None;
    }

    /// The window got focus: the end to show now.
    pub fn focused(&mut self) -> Option<crate::features::live::logic::Reason> {
        self.0.take()
    }
}

/// Why a screenshot was not saved or not taken, in a few words (data-model.md "Outcome").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    FolderNotFound,
    NoPermission,
    DiskFull,
    WriteError,
    ImageError,
}

impl EventNotice {
    /// The balloon's kind (main.slint `event-notice-kind`): its icon and color.
    pub fn kind(&self) -> &'static str {
        use crate::features::preview::logic::NoticeKind;
        match self {
            Self::Device { kind, .. } => match kind {
                NoticeKind::Connected => "connected",
                NoticeKind::Reconnected => "reconnected",
                NoticeKind::Disconnected => "disconnected",
            },
            Self::Saved(_) => "saved",
            Self::SavedNotCopied(_) => "saved-not-copied",
            Self::CopiedNotSaved(_) => "copied-not-saved",
            Self::Failed(_) => "failed",
            Self::RecordingSaved(saved) if saved.reason.is_none() && saved.missing.is_zero() => "recording-saved",
            Self::RecordingSaved(_) | Self::RecordingReduced(_) | Self::RecordingCapped | Self::RecordingOverloaded => {
                "recording-ended"
            }
            Self::RecordingRefused(_) | Self::RecordingNotStarted(_) => "recording-failed",
            Self::NotRecording | Self::NotLive => "failed",
            Self::LiveRefused { .. } => "live-failed",
            Self::LiveEnded(_) | Self::LiveReduced(_) | Self::LiveCapped | Self::LiveOverloaded => "live-ended",
        }
    }

    /// What its button does, if it has one.
    pub fn action(&self) -> Option<NoticeAction> {
        match self {
            Self::Device { device, open, .. } => open.then(|| NoticeAction::Open(device.clone())),
            Self::Saved(path) | Self::SavedNotCopied(path) => Some(NoticeAction::Show(path.clone())),
            Self::CopiedNotSaved(_) => Some(NoticeAction::Settings),
            Self::Failed(_) => None,
            Self::RecordingSaved(saved) => Some(NoticeAction::Show(saved.path.clone())),
            // Where a start that did not record is fixed (FR-035b).
            Self::RecordingRefused(refusal) => {
                use crate::features::recording::logic::Refusal as R;
                match refusal {
                    R::FolderNotCreatable(_) | R::LowSpace(_) => Some(NoticeAction::RecordingFolder),
                    R::NoSource => Some(NoticeAction::RecordSource),
                    R::NoEncoder => None,
                }
            }
            Self::RecordingNotStarted(error) => match error {
                RecordError::DiskFull | RecordError::NotWritable => Some(NoticeAction::RecordingFolder),
                RecordError::EncoderFailed(_) => Some(NoticeAction::RetryRecording),
                RecordError::Other(_) => None,
            },
            Self::NotRecording | Self::NotLive => None,
            // Where a start that did not become a live is fixed (direct link FR-033).
            Self::LiveRefused { refusal, .. } => refusal.action().map(|action| match action {
                crate::features::live::logic::Action::Settings => NoticeAction::LiveSettings,
                crate::features::live::logic::Action::ChooseSource => NoticeAction::LiveSource,
                crate::features::live::logic::Action::TryAgain => NoticeAction::RetryLive,
            }),
            Self::LiveEnded(_)
            | Self::RecordingReduced(_)
            | Self::LiveReduced(_)
            | Self::RecordingCapped
            | Self::LiveCapped
            | Self::RecordingOverloaded
            | Self::LiveOverloaded => None,
        }
    }
}

/// What an event notice's button does. A system notification carries it in its tag, which comes
/// back when its button is clicked (research R13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeAction {
    /// **Open** the device with this id (device preview FR-027); its tag is the id alone.
    Open(String),
    /// **Show** the file in the file manager (screenshot FR-009).
    Show(PathBuf),
    /// **Settings**, on the screenshots folder (screenshot FR-008).
    Settings,
    /// **Settings**, on the recordings folder (recording FR-035b).
    RecordingFolder,
    /// **Choose source**: the Record panel on its source category (recording FR-035b).
    RecordSource,
    /// **Try again**: a new start with the saved choices (recording FR-035b).
    RetryRecording,
    /// **Settings**, on Streaming with the Port row lit (direct link FR-033).
    LiveSettings,
    /// **Choose source**: the Stream panel on Source (direct link FR-033).
    LiveSource,
    /// **Try again**: Go live again with the saved choices (direct link FR-033).
    RetryLive,
}

const SHOW_TAG: &str = "show:";
const SETTINGS_TAG: &str = "settings:screenshot";
const RECORDING_FOLDER_TAG: &str = "settings:recording";
const RECORD_SOURCE_TAG: &str = "record:source";
const RETRY_RECORDING_TAG: &str = "record:retry";
const LIVE_SETTINGS_TAG: &str = "settings:live";
const LIVE_SOURCE_TAG: &str = "live:source";
const RETRY_LIVE_TAG: &str = "live:retry";

impl NoticeAction {
    pub fn tag(&self) -> String {
        match self {
            Self::Open(device) => device.clone(),
            Self::Show(path) => format!("{SHOW_TAG}{}", path.to_string_lossy()),
            Self::Settings => SETTINGS_TAG.to_owned(),
            Self::RecordingFolder => RECORDING_FOLDER_TAG.to_owned(),
            Self::RecordSource => RECORD_SOURCE_TAG.to_owned(),
            Self::RetryRecording => RETRY_RECORDING_TAG.to_owned(),
            Self::LiveSettings => LIVE_SETTINGS_TAG.to_owned(),
            Self::LiveSource => LIVE_SOURCE_TAG.to_owned(),
            Self::RetryLive => RETRY_LIVE_TAG.to_owned(),
        }
    }

    /// The action a tag names; a tag of none of the other forms is a device id.
    pub fn from_tag(tag: &str) -> Self {
        if tag == SETTINGS_TAG {
            Self::Settings
        } else if tag == RECORDING_FOLDER_TAG {
            Self::RecordingFolder
        } else if tag == RECORD_SOURCE_TAG {
            Self::RecordSource
        } else if tag == RETRY_RECORDING_TAG {
            Self::RetryRecording
        } else if tag == LIVE_SETTINGS_TAG {
            Self::LiveSettings
        } else if tag == LIVE_SOURCE_TAG {
            Self::LiveSource
        } else if tag == RETRY_LIVE_TAG {
            Self::RetryLive
        } else if let Some(path) = tag.strip_prefix(SHOW_TAG) {
            Self::Show(PathBuf::from(path))
        } else {
            Self::Open(tag.to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_notices_have_their_kind_and_action() {
        use crate::features::preview::logic::NoticeKind;
        let device = |kind, open| EventNotice::Device {
            kind,
            device: "usb:1234".into(),
            name: "C920".into(),
            open,
        };
        let open = Some(NoticeAction::Open("usb:1234".into()));
        assert_eq!(device(NoticeKind::Connected, true).kind(), "connected");
        assert_eq!(device(NoticeKind::Connected, true).action(), open);
        assert_eq!(device(NoticeKind::Reconnected, false).kind(), "reconnected");
        assert_eq!(device(NoticeKind::Disconnected, false).kind(), "disconnected");
        assert_eq!(device(NoticeKind::Disconnected, false).action(), None);
        let file = PathBuf::from("C:/Pictures/CapturaX/CapturaX 2026-11-22 10-00-00.png");
        let show = Some(NoticeAction::Show(file.clone()));
        let reduced = Reduced {
            size: (4096, 1152),
            codec: record::encoders::Codec::H264,
        };
        let cases = [
            (EventNotice::Saved(file.clone()), "saved", show.clone()),
            (EventNotice::SavedNotCopied(file), "saved-not-copied", show),
            (
                EventNotice::CopiedNotSaved(Reason::DiskFull),
                "copied-not-saved",
                Some(NoticeAction::Settings),
            ),
            (EventNotice::Failed(Reason::ImageError), "failed", None),
            (EventNotice::NotRecording, "failed", None),
            (EventNotice::NotLive, "failed", None),
            (EventNotice::RecordingReduced(reduced), "recording-ended", None),
            (EventNotice::LiveReduced(reduced), "live-ended", None),
            (EventNotice::RecordingCapped, "recording-ended", None),
            (EventNotice::LiveCapped, "live-ended", None),
            (EventNotice::RecordingOverloaded, "recording-ended", None),
            (EventNotice::LiveOverloaded, "live-ended", None),
        ];
        for (notice, kind, action) in cases {
            assert_eq!(notice.kind(), kind);
            assert_eq!(notice.action(), action, "{kind}");
        }
        // Recordings: saved plainly, ended by itself or with a missing source, refused.
        let saved = |reason, missing| {
            EventNotice::RecordingSaved(crate::features::recording::logic::Saved {
                path: PathBuf::from("D:/Videos/CapturaX/CapturaX 2026-12-02 10-00-00.mp4"),
                reason,
                missing: std::time::Duration::from_secs(missing),
            })
        };
        let show = Some(NoticeAction::Show(PathBuf::from(
            "D:/Videos/CapturaX/CapturaX 2026-12-02 10-00-00.mp4",
        )));
        assert_eq!(saved(None, 0).kind(), "recording-saved");
        assert_eq!(saved(None, 0).action(), show);
        assert_eq!(
            saved(Some(crate::features::recording::logic::Reason::DiskFull), 0).kind(),
            "recording-ended"
        );
        assert_eq!(saved(None, 3).kind(), "recording-ended");
        assert_eq!(saved(None, 3).action(), show);
        // A start that did not record: the button leads to the fix (FR-035b).
        use crate::features::recording::logic::Refusal;
        let folder = || PathBuf::from("Z:/Rec");
        let refusals = [
            (
                Refusal::FolderNotCreatable(folder()),
                Some(NoticeAction::RecordingFolder),
            ),
            (Refusal::LowSpace(folder()), Some(NoticeAction::RecordingFolder)),
            (Refusal::NoSource, Some(NoticeAction::RecordSource)),
            (Refusal::NoEncoder, None),
        ];
        for (refusal, action) in refusals {
            let refused = EventNotice::RecordingRefused(refusal.clone());
            assert_eq!(refused.kind(), "recording-failed");
            assert_eq!(refused.action(), action, "{refusal:?}");
        }
        let failures = [
            (RecordError::DiskFull, Some(NoticeAction::RecordingFolder)),
            (RecordError::NotWritable, Some(NoticeAction::RecordingFolder)),
            (
                RecordError::EncoderFailed(record::encoders::Failure::Repeats),
                Some(NoticeAction::RetryRecording),
            ),
            (RecordError::Other("eos".into()), None),
        ];
        for (error, action) in failures {
            let failed = EventNotice::RecordingNotStarted(error.clone());
            assert_eq!(failed.kind(), "recording-failed");
            assert_eq!(failed.action(), action, "{error:?}");
        }
        // A Go live that did not start a live: the button leads to the fix (direct link FR-033);
        // a live that ended by itself has none.
        use crate::features::live::logic::Refusal as LiveRefusal;
        let live_refusals = [
            (LiveRefusal::PortInUse, Some(NoticeAction::LiveSettings)),
            (LiveRefusal::PortRefused, Some(NoticeAction::LiveSettings)),
            (LiveRefusal::NoSource, Some(NoticeAction::LiveSource)),
            (LiveRefusal::EncoderFailed, Some(NoticeAction::RetryLive)),
            (LiveRefusal::Other("gone".into()), None),
        ];
        for (refusal, action) in live_refusals {
            let refused = EventNotice::LiveRefused {
                refusal: refusal.clone(),
                port: 8787,
            };
            assert_eq!(refused.kind(), "live-failed");
            assert_eq!(refused.action(), action, "{refusal:?}");
        }
        let ended = EventNotice::LiveEnded(crate::features::live::logic::Reason::Sleep);
        assert_eq!(ended.kind(), "live-ended");
        assert_eq!(ended.action(), None);
        // The reason changes the text only.
        use Reason::*;
        for reason in [FolderNotFound, NoPermission, DiskFull, WriteError, ImageError] {
            assert_eq!(
                EventNotice::CopiedNotSaved(reason).action(),
                Some(NoticeAction::Settings)
            );
            assert_eq!(EventNotice::Failed(reason).action(), None);
        }
    }

    #[test]
    fn an_end_without_focus_shows_once_at_the_next_focus() {
        use crate::features::live::logic::Reason;
        let mut unseen = UnseenEnd::default();
        assert_eq!(unseen.focused(), None);
        unseen.ended(Reason::Sleep, false);
        assert_eq!(unseen.focused(), Some(Reason::Sleep));
        assert_eq!(unseen.focused(), None, "once");
        unseen.ended(Reason::Sleep, true);
        assert_eq!(unseen.focused(), None, "seen in the app");
        unseen.ended(Reason::WindowClosed, false);
        unseen.started();
        assert_eq!(unseen.focused(), None, "another live started");
    }

    #[test]
    fn notice_actions_go_through_their_tags() {
        let actions = [
            NoticeAction::Open("usb:1234".into()),
            NoticeAction::Open(r"\\?\usb#vid_046d&pid_082d#8&1a2b#{e5323777}\global".into()),
            NoticeAction::Show(PathBuf::from(
                r"D:\Pictures\CapturaX\CapturaX 2026-11-22 10-00-00 (2).png",
            )),
            NoticeAction::Show(PathBuf::from(
                "/home/me/Pictures/CapturaX/CapturaX 2026-11-22 10-00-00.png",
            )),
            NoticeAction::Settings,
            NoticeAction::RecordingFolder,
            NoticeAction::RecordSource,
            NoticeAction::RetryRecording,
            NoticeAction::LiveSettings,
            NoticeAction::LiveSource,
            NoticeAction::RetryLive,
        ];
        for action in actions {
            assert_eq!(NoticeAction::from_tag(&action.tag()), action);
        }
        assert_eq!(NoticeAction::Settings.tag(), "settings:screenshot");
        assert_eq!(NoticeAction::Show(PathBuf::from("/a.png")).tag(), "show:/a.png");
    }

    /// The settings notices by a short name: `a` is the info one.
    fn notice(id: &'static str) -> Notice {
        match id {
            "a" => Notice::Fallback("D:/Settings".into()),
            "b" => Notice::NotKept,
            _ => Notice::Held,
        }
    }

    #[test]
    fn shows_one_at_a_time_in_order() {
        let mut n = Queue::default();
        assert!(n.current().is_none());
        assert!(n.push(notice("a")));
        assert!(n.push(notice("b")));
        assert_eq!(n.current(), Some(&notice("a")));
        n.dismiss();
        assert_eq!(n.current(), Some(&notice("b")));
        n.dismiss();
        assert!(n.current().is_none());
        n.dismiss();
        assert!(n.current().is_none());
    }

    #[test]
    fn each_id_once_per_run() {
        let mut n = Queue::default();
        assert!(n.push(notice("a")));
        assert!(!n.push(notice("a")), "while shown");
        n.dismiss();
        assert!(!n.push(notice("a")), "after dismissal");
        assert!(n.current().is_none());
    }

    #[test]
    fn settings_notices_have_their_id_and_kind() {
        let damaged = settings_damaged(Path::new("D:/CapturaX/settings.damaged.toml"));
        assert_eq!(damaged, Notice::Damaged("settings.damaged.toml".into()));
        assert_eq!(damaged.id(), "settings-damaged");
        assert_eq!(damaged.kind(), Kind::Warning);
        let held = settings_held();
        assert_eq!((held.id(), held.kind()), ("settings-held", Kind::Warning));
        let fallback = settings_fallback(Path::new("D:/Settings"));
        assert_eq!((fallback.id(), fallback.kind()), ("settings-fallback", Kind::Info));
        let not_kept = settings_not_kept();
        assert_eq!((not_kept.id(), not_kept.kind()), ("settings-not-kept", Kind::Warning));
    }

    fn handle(notices: &mut Notices, event: Event) -> Outs {
        use std::time::{Instant, SystemTime};

        use crate::core::{Facts, Os};
        let settings = settings::Settings::default();
        let facts = Facts::default();
        let ctx = Ctx {
            now: Instant::now(),
            wall: SystemTime::now(),
            settings: &settings,
            facts: &facts,
            os: Os::Windows,
        };
        notices.handle(event, &ctx)
    }

    #[test]
    fn the_settings_notice_shows_its_queue_and_closes() {
        let mut notices = Notices::default();
        assert_eq!(
            handle(&mut notices, Event::Settings(notice("a"))),
            [Out::Do(Command::ShowSettings(Some(notice("a"))))]
        );
        // Waiting: the balloon shows the first still; the same id again is dropped.
        assert_eq!(
            handle(&mut notices, Event::Settings(notice("b"))),
            [Out::Do(Command::ShowSettings(Some(notice("a"))))]
        );
        assert!(handle(&mut notices, Event::Settings(notice("a"))).is_empty());
        assert_eq!(
            handle(&mut notices, Event::Dismiss),
            [Out::Do(Command::ShowSettings(Some(notice("b"))))]
        );
        assert_eq!(
            handle(&mut notices, Event::Dismiss),
            [Out::Do(Command::ShowSettings(None))]
        );
    }

    #[test]
    fn event_notices_show_in_the_app_while_focused_else_in_the_system() {
        let mut notices = Notices::default();
        assert_eq!(
            handle(&mut notices, Event::Show(EventNotice::NotLive)),
            [Out::Do(Command::ShowSystem(EventNotice::NotLive))]
        );
        assert!(handle(&mut notices, Event::Focus(true)).is_empty());
        assert_eq!(
            handle(&mut notices, Event::Show(EventNotice::NotLive)),
            [Out::Do(Command::ShowInApp(EventNotice::NotLive, 1))]
        );
        // The same notice again still shows: a new serial.
        assert_eq!(
            handle(&mut notices, Event::Show(EventNotice::NotLive)),
            [Out::Do(Command::ShowInApp(EventNotice::NotLive, 2))]
        );
        assert!(handle(&mut notices, Event::Focus(false)).is_empty());
        assert_eq!(
            handle(&mut notices, Event::Show(EventNotice::NotRecording)),
            [Out::Do(Command::ShowSystem(EventNotice::NotRecording))]
        );
    }

    #[test]
    fn a_live_ended_unseen_shows_again_at_the_next_focus() {
        use crate::features::live::logic::Reason;
        let ended = EventNotice::LiveEnded(Reason::Sleep);
        let mut notices = Notices::default();
        assert_eq!(
            handle(&mut notices, Event::LiveEnded(Reason::Sleep)),
            [Out::Do(Command::ShowSystem(ended.clone()))]
        );
        // Losing the focus again does not use it up.
        assert!(handle(&mut notices, Event::Focus(false)).is_empty());
        assert_eq!(
            handle(&mut notices, Event::Focus(true)),
            [Out::Do(Command::ShowInApp(ended.clone(), 1))]
        );
        assert!(handle(&mut notices, Event::Focus(true)).is_empty(), "once");
        // Another live started before the focus came back: nothing.
        handle(&mut notices, Event::Focus(false));
        handle(&mut notices, Event::LiveEnded(Reason::Sleep));
        assert!(handle(&mut notices, Event::LiveStarted).is_empty());
        assert!(handle(&mut notices, Event::Focus(true)).is_empty());
        // Seen in the app: not again.
        assert_eq!(
            handle(&mut notices, Event::LiveEnded(Reason::Sleep)),
            [Out::Do(Command::ShowInApp(ended, 2))]
        );
        handle(&mut notices, Event::Focus(false));
        assert!(handle(&mut notices, Event::Focus(true)).is_empty());
    }

    #[test]
    fn a_language_change_reads_the_notices_on_screen_again() {
        let mut notices = Notices::default();
        assert_eq!(
            handle(&mut notices, Event::LanguageChanged),
            [Out::Do(Command::ShowSettings(None))]
        );
        handle(&mut notices, Event::Settings(notice("b")));
        handle(&mut notices, Event::Focus(true));
        handle(&mut notices, Event::Show(EventNotice::NotLive));
        assert_eq!(
            handle(&mut notices, Event::LanguageChanged),
            [
                Out::Do(Command::ShowSettings(Some(notice("b")))),
                Out::Do(Command::Retext(EventNotice::NotLive))
            ]
        );
    }

    #[test]
    fn a_button_tells_its_action_after_the_window_or_shows_the_file() {
        let mut notices = Notices::default();
        let mut act = |action: NoticeAction, system| {
            handle(
                &mut notices,
                Event::Action {
                    tag: action.tag(),
                    system,
                },
            )
        };
        let shown = Out::Tell(Note::WindowAsked);
        let told = |action| Out::Tell(Note::NoticeActed(action));
        assert_eq!(
            act(NoticeAction::Show(PathBuf::from("a.png")), true),
            [Out::Do(Command::ShowFile(PathBuf::from("a.png")))]
        );
        // Open chooses the device before the window shows.
        assert_eq!(
            act(NoticeAction::Open("card".into()), true),
            [told(NoticeAction::Open("card".into())), shown.clone()]
        );
        assert_eq!(
            act(NoticeAction::Open("card".into()), false),
            [told(NoticeAction::Open("card".into()))]
        );
        for action in [
            NoticeAction::Settings,
            NoticeAction::RecordingFolder,
            NoticeAction::RecordSource,
            NoticeAction::LiveSettings,
            NoticeAction::LiveSource,
        ] {
            assert_eq!(act(action.clone(), true), [shown.clone(), told(action.clone())]);
            assert_eq!(act(action.clone(), false), [told(action)]);
        }
        // Try again leaves the window as it is.
        for action in [NoticeAction::RetryRecording, NoticeAction::RetryLive] {
            assert_eq!(act(action.clone(), true), [told(action)]);
        }
    }
}
