//! The settings notices' queue (app shell FR-034, here FR-033; data-model.md "State message and
//! notice"): one notice shown at a time in the notice balloon, in the corner of the Notification
//! position setting, the rest waiting; each id is shown at most once per run.
//!
//! And the event notices (device preview FR-027, screenshot FR-008, research R13; recording
//! FR-032): one at a time, the latest replacing the one shown, in the event notice balloon or as a
//! system notification.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use record::pipeline::RecordError;

use crate::ui::Texts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Info,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Notice {
    /// Identifier, for example `settings-damaged`.
    pub id: &'static str,
    pub kind: Kind,
    /// Reads the title from `Texts`, again after a language change.
    pub title: fn(&Texts<'_>) -> slint::SharedString,
    /// Reads the text from `Texts` (research R7), again after a language change (FR-022), with
    /// `arg` (a folder or file it names; empty when it names none).
    pub text: fn(&Texts<'_>, &str) -> slint::SharedString,
    pub arg: String,
}

/// `settings-fallback` (FR-027): the app's folder is read-only, settings go to `folder`.
pub fn settings_fallback(folder: &Path) -> Notice {
    Notice {
        id: "settings-fallback",
        kind: Kind::Info,
        title: |texts| texts.get_settings_fallback_title(),
        text: |texts, folder| texts.invoke_settings_fallback(folder.into()),
        arg: folder.display().to_string(),
    }
}

/// `settings-not-kept` (FR-028): no folder is writable, settings live in memory.
pub fn settings_not_kept() -> Notice {
    Notice {
        id: "settings-not-kept",
        kind: Kind::Warning,
        title: |texts| texts.get_settings_not_kept_title(),
        text: |texts, _| texts.invoke_settings_not_kept(),
        arg: String::new(),
    }
}

/// `settings-damaged` (FR-030): defaults are in use; the damaged file was kept as `kept_as`
/// (beside the settings file, so only its name is shown), or could not be set aside.
pub fn settings_damaged(kept_as: Option<&Path>) -> Notice {
    let name = kept_as
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned());
    Notice {
        id: "settings-damaged",
        kind: Kind::Warning,
        title: |texts| texts.get_settings_damaged_title(),
        text: |texts, name| match name {
            "" => texts.invoke_settings_unreadable(),
            name => texts.invoke_settings_damaged(name.into()),
        },
        arg: name.unwrap_or_default(),
    }
}

#[derive(Default)]
pub struct Notices {
    seen: HashSet<&'static str>,
    current: Option<Notice>,
    waiting: VecDeque<Notice>,
}

impl Notices {
    /// Queues a notice; false if its id was already queued or shown in this run.
    pub fn push(&mut self, notice: Notice) -> bool {
        if !self.seen.insert(notice.id) {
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

/// An event notice (research R13), kept to redo its text in another language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventNotice {
    /// A device joined or left (device preview FR-027).
    Device {
        kind: crate::preview::NoticeKind,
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
    RecordingSaved(crate::recording::Saved),
    /// Recording edge cases: Start was refused.
    RecordingRefused(crate::recording::Refusal),
    /// The recording's pipeline did not start (FR-025 edge case).
    RecordingNotStarted(record::pipeline::RecordError),
    /// The recording screenshot's key while nothing records (FR-036).
    NotRecording,
    /// The live screenshot's key while no live runs (direct link FR-036).
    NotLive,
    /// Direct link FR-033: Go live did not start a live; `port` is the start's, for "Port <n>
    /// unavailable.".
    LiveRefused {
        refusal: crate::live::Refusal,
        port: u16,
    },
    /// Direct link FR-033: the live ended by itself.
    LiveEnded(crate::live::Reason),
}

/// A live that ended by itself while the window had no focus (direct link FR-033): its system
/// notification is easy to miss, so the app shows it too, once, when the window gets focus.
#[derive(Default)]
pub struct UnseenEnd(Option<crate::live::Reason>);

impl UnseenEnd {
    /// A live ended by itself.
    pub fn ended(&mut self, reason: crate::live::Reason, focused: bool) {
        self.0 = (!focused).then_some(reason);
    }

    /// Another live starts: the end is old news.
    pub fn started(&mut self) {
        self.0 = None;
    }

    /// The window got focus: the end to show now.
    pub fn focused(&mut self) -> Option<crate::live::Reason> {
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
        use crate::preview::NoticeKind;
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
            Self::RecordingSaved(_) => "recording-ended",
            Self::RecordingRefused(_) | Self::RecordingNotStarted(_) => "recording-failed",
            Self::NotRecording | Self::NotLive => "failed",
            Self::LiveRefused { .. } => "live-failed",
            Self::LiveEnded(_) => "live-ended",
        }
    }

    /// The text in the current language ("C920 connected", "Screenshot saved").
    pub fn text(&self, texts: &Texts<'_>) -> slint::SharedString {
        use crate::preview::NoticeKind;
        match self {
            Self::Device { kind, name, .. } => {
                let name = name.as_str().into();
                match kind {
                    NoticeKind::Connected => texts.invoke_notice_connected(name),
                    NoticeKind::Reconnected => texts.invoke_notice_reconnected(name),
                    NoticeKind::Disconnected => texts.invoke_notice_disconnected(name),
                }
            }
            Self::Saved(_) => texts.get_notice_screenshot_saved(),
            Self::SavedNotCopied(_) => texts.get_notice_screenshot_saved_not_copied(),
            Self::CopiedNotSaved(reason) => texts.invoke_notice_screenshot_copied_not_saved(reason.text(texts)),
            Self::Failed(reason) => texts.invoke_notice_screenshot_failed(reason.text(texts)),
            Self::RecordingSaved(saved) => saved_text(texts, saved),
            Self::RecordingRefused(refusal) => refusal_text(texts, refusal),
            Self::RecordingNotStarted(error) => match error {
                RecordError::EncoderFailed => texts.get_recording_encoder_failed(),
                other => texts.invoke_recording_not_started(error_text(texts, other)),
            },
            Self::NotRecording => texts.get_notice_not_recording(),
            Self::NotLive => texts.get_notice_not_live(),
            Self::LiveRefused { refusal, port } => live_refusal_text(texts, refusal, *port),
            Self::LiveEnded(reason) => {
                use crate::live::Reason as R;
                let reason = match reason {
                    R::WindowClosed => texts.get_recording_window_closed(),
                    R::SourceError => texts.get_live_source_error(),
                    R::EncoderFailed => texts.get_live_encoder_failure(),
                    R::Sleep => texts.get_live_sleep(),
                    R::SharingStopped => texts.get_recording_sharing_stopped(),
                };
                format!("{} · {reason}", texts.get_live_ended()).into()
            }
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
                use crate::recording::Refusal as R;
                match refusal {
                    R::FolderNotCreatable(_) | R::LowSpace(_) => Some(NoticeAction::RecordingFolder),
                    R::NoSource => Some(NoticeAction::RecordSource),
                    R::NoEncoder => None,
                }
            }
            Self::RecordingNotStarted(error) => match error {
                RecordError::DiskFull | RecordError::NotWritable => Some(NoticeAction::RecordingFolder),
                RecordError::EncoderFailed => Some(NoticeAction::RetryRecording),
                RecordError::Other(_) => None,
            },
            Self::NotRecording | Self::NotLive => None,
            // Where a start that did not become a live is fixed (direct link FR-033).
            Self::LiveRefused { refusal, .. } => refusal.action().map(|action| match action {
                crate::live::Action::Settings => NoticeAction::LiveSettings,
                crate::live::Action::ChooseSource => NoticeAction::LiveSource,
                crate::live::Action::TryAgain => NoticeAction::RetryLive,
            }),
            Self::LiveEnded(_) => None,
        }
    }
}

/// Why Go live did not start a live (direct link FR-033).
fn live_refusal_text(texts: &Texts<'_>, refusal: &crate::live::Refusal, port: u16) -> slint::SharedString {
    use crate::live::Refusal as R;
    match refusal {
        R::PortInUse | R::PortRefused => texts.invoke_live_port_unavailable(port.to_string().into()),
        R::NoSource => texts.get_live_no_source(),
        R::EncoderFailed => texts.get_recording_encoder_failed(),
        R::Other(reason) => texts.invoke_live_not_started(reason.as_str().into()),
    }
}

/// "Recording saved: <file>", then " · " and the reason when it ended by itself, then " · Source
/// missing for 2 min 10 s" when it was (FR-013a, FR-032).
fn saved_text(texts: &Texts<'_>, saved: &crate::recording::Saved) -> slint::SharedString {
    use crate::recording::Reason as R;
    let file = saved
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut parts = vec![texts.invoke_notice_recording_saved(file.into())];
    parts.extend(saved.reason.map(|reason| match reason {
        R::WindowClosed => texts.get_recording_window_closed(),
        R::SharingStopped => texts.get_recording_sharing_stopped(),
        R::DiskFull => texts.get_recording_disk_full(),
        R::NotWritable => texts.get_recording_folder_not_writable(),
        R::User | R::Quit | R::Error => texts.get_recording_error(),
    }));
    if !saved.missing.is_zero() {
        let time = crate::recording::missing_text(saved.missing);
        parts.push(texts.invoke_recording_source_missing(time.into()));
    }
    parts.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" · ").into()
}

/// Why Start was refused (recording edge cases).
fn refusal_text(texts: &Texts<'_>, refusal: &crate::recording::Refusal) -> slint::SharedString {
    use crate::recording::Refusal as R;
    match refusal {
        R::FolderNotCreatable(folder) => {
            texts.invoke_recording_folder_not_creatable(folder.display().to_string().into())
        }
        R::LowSpace(folder) => texts.invoke_recording_low_space(folder.display().to_string().into()),
        R::NoSource => texts.get_recording_no_source(),
        R::NoEncoder => texts.get_recording_no_encoder(),
    }
}

/// A pipeline error in a few words.
fn error_text(texts: &Texts<'_>, error: &RecordError) -> slint::SharedString {
    match error {
        RecordError::DiskFull => texts.get_recording_disk_full(),
        RecordError::NotWritable => texts.get_recording_folder_not_writable(),
        RecordError::EncoderFailed | RecordError::Other(_) => texts.get_recording_error(),
    }
}

impl Reason {
    fn text(self, texts: &Texts<'_>) -> slint::SharedString {
        match self {
            Self::FolderNotFound => texts.get_screenshot_folder_not_found(),
            Self::NoPermission => texts.get_screenshot_no_permission(),
            Self::DiskFull => texts.get_screenshot_disk_full(),
            Self::WriteError => texts.get_screenshot_write_error(),
            Self::ImageError => texts.get_screenshot_image_error(),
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

    /// The button's label in the current language.
    pub fn label(&self, texts: &Texts<'_>) -> slint::SharedString {
        match self {
            Self::Open(_) => texts.get_notice_open(),
            Self::Show(_) => texts.get_notice_show(),
            Self::Settings | Self::RecordingFolder | Self::LiveSettings => texts.get_notice_settings(),
            Self::RecordSource | Self::LiveSource => texts.get_notice_choose_source(),
            Self::RetryRecording | Self::RetryLive => texts.get_try_again(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_notices_have_their_kind_and_action() {
        use crate::preview::NoticeKind;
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
        ];
        for (notice, kind, action) in cases {
            assert_eq!(notice.kind(), kind);
            assert_eq!(notice.action(), action, "{kind}");
        }
        // Recordings: saved plainly, ended by itself or with a missing source, refused.
        let saved = |reason, missing| {
            EventNotice::RecordingSaved(crate::recording::Saved {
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
            saved(Some(crate::recording::Reason::DiskFull), 0).kind(),
            "recording-ended"
        );
        assert_eq!(saved(None, 3).kind(), "recording-ended");
        assert_eq!(saved(None, 3).action(), show);
        // A start that did not record: the button leads to the fix (FR-035b).
        use crate::recording::Refusal;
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
            (RecordError::EncoderFailed, Some(NoticeAction::RetryRecording)),
            (RecordError::Other("eos".into()), None),
        ];
        for (error, action) in failures {
            let failed = EventNotice::RecordingNotStarted(error.clone());
            assert_eq!(failed.kind(), "recording-failed");
            assert_eq!(failed.action(), action, "{error:?}");
        }
        // A Go live that did not start a live: the button leads to the fix (direct link FR-033);
        // a live that ended by itself has none.
        use crate::live::Refusal as LiveRefusal;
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
        let ended = EventNotice::LiveEnded(crate::live::Reason::Sleep);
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
        use crate::live::Reason;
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

    fn notice(id: &'static str) -> Notice {
        let kind = if id == "a" { Kind::Info } else { Kind::Warning };
        Notice {
            id,
            kind,
            title: |texts| texts.get_app_name(),
            text: |texts, _| texts.get_app_name(),
            arg: String::new(),
        }
    }

    #[test]
    fn shows_one_at_a_time_in_order() {
        let mut n = Notices::default();
        assert!(n.current().is_none());
        assert!(n.push(notice("a")));
        assert!(n.push(notice("b")));
        assert_eq!(n.current().map(|c| c.id), Some("a"));
        n.dismiss();
        assert_eq!(n.current().map(|c| c.id), Some("b"));
        n.dismiss();
        assert!(n.current().is_none());
        n.dismiss();
        assert!(n.current().is_none());
    }

    #[test]
    fn each_id_once_per_run() {
        let mut n = Notices::default();
        assert!(n.push(notice("a")));
        assert!(!n.push(notice("a")), "while shown");
        n.dismiss();
        assert!(!n.push(notice("a")), "after dismissal");
        assert!(n.current().is_none());
    }
}
