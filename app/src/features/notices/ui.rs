//! The notices: their texts in the language shown, read from the catalog, and the balloons.

use record::pipeline::RecordError;
use slint::{Global, SharedString};

use super::logic::{EventNotice, Kind, Notice, NoticeAction, Reason};
use crate::panels::ui::reduced_text;
use crate::ui::{AppWindow, NoticeKind, Texts};

/// The settings notice's title.
pub fn title(notice: &Notice, texts: &Texts<'_>) -> SharedString {
    match notice {
        Notice::Fallback(_) => texts.get_settings_fallback_title(),
        Notice::NotKept => texts.get_settings_not_kept_title(),
        Notice::Damaged(_) => texts.get_settings_damaged_title(),
    }
}

/// The settings notice's text (research R7), with the folder or file it names.
pub fn text(notice: &Notice, texts: &Texts<'_>) -> SharedString {
    match notice {
        Notice::Fallback(folder) => texts.invoke_settings_fallback(folder.as_str().into()),
        Notice::NotKept => texts.invoke_settings_not_kept(),
        Notice::Damaged(None) => texts.invoke_settings_unreadable(),
        Notice::Damaged(Some(name)) => texts.invoke_settings_damaged(name.as_str().into()),
    }
}

/// Shows the settings notice balloon with `notice`, or hides it.
pub fn show_settings(app: &AppWindow, notice: Option<&Notice>) {
    match notice {
        Some(n) => {
            app.set_notice_kind(match n.kind() {
                Kind::Info => NoticeKind::Info,
                Kind::Warning => NoticeKind::Warning,
            });
            let texts = Texts::get(app);
            app.set_notice_title(title(n, &texts));
            app.set_notice_text(text(n, &texts));
            app.set_notice_visible(true);
        }
        None => app.set_notice_visible(false),
    }
}

/// Shows `notice` in the event notice balloon; `serial` makes the same notice show again.
pub fn show_in_app(app: &AppWindow, notice: &EventNotice, serial: i32) {
    let texts = Texts::get(app);
    let action = notice.action();
    app.set_event_notice_kind(notice.kind().into());
    app.set_event_notice_text(event_text(notice, &texts));
    app.set_event_notice_action_label(action.as_ref().map(|a| action_label(a, &texts)).unwrap_or_default());
    app.set_event_notice_tag(action.as_ref().map(NoticeAction::tag).unwrap_or_default().into());
    app.set_event_notice_serial(serial);
}

/// The event notice balloon's texts in the language shown.
pub fn retext(app: &AppWindow, notice: &EventNotice) {
    let texts = Texts::get(app);
    app.set_event_notice_text(event_text(notice, &texts));
    let label = notice.action().map(|a| action_label(&a, &texts)).unwrap_or_default();
    app.set_event_notice_action_label(label);
}

/// The text in the current language ("C920 connected", "Screenshot saved").
pub fn event_text(notice: &EventNotice, texts: &Texts<'_>) -> SharedString {
    use crate::features::preview::logic::NoticeKind;
    match notice {
        EventNotice::Device { kind, name, .. } => {
            let name = name.as_str().into();
            match kind {
                NoticeKind::Connected => texts.invoke_notice_connected(name),
                NoticeKind::Reconnected => texts.invoke_notice_reconnected(name),
                NoticeKind::Disconnected => texts.invoke_notice_disconnected(name),
            }
        }
        EventNotice::Saved(_) => texts.get_notice_screenshot_saved(),
        EventNotice::SavedNotCopied(_) => texts.get_notice_screenshot_saved_not_copied(),
        EventNotice::CopiedNotSaved(reason) => {
            texts.invoke_notice_screenshot_copied_not_saved(reason_text(*reason, texts))
        }
        EventNotice::Failed(reason) => texts.invoke_notice_screenshot_failed(reason_text(*reason, texts)),
        EventNotice::RecordingSaved(saved) => saved_text(texts, saved),
        EventNotice::RecordingRefused(refusal) => refusal_text(texts, refusal),
        EventNotice::RecordingNotStarted(error) => match error {
            RecordError::EncoderFailed(_) => texts.get_recording_encoder_failed(),
            other => texts.invoke_recording_not_started(error_text(texts, other)),
        },
        EventNotice::RecordingReduced(reduced) => {
            format!("{} · {}", texts.get_recording(), reduced_text(texts, reduced)).into()
        }
        EventNotice::LiveReduced(reduced) => {
            format!("{} · {}", texts.get_hotkey_live(), reduced_text(texts, reduced)).into()
        }
        EventNotice::RecordingCapped => format!("{} · {}", texts.get_recording(), texts.get_capture_capped()).into(),
        EventNotice::LiveCapped => format!("{} · {}", texts.get_hotkey_live(), texts.get_capture_capped()).into(),
        EventNotice::RecordingOverloaded | EventNotice::LiveOverloaded => texts.get_encoder_overloaded(),
        EventNotice::NotRecording => texts.get_notice_not_recording(),
        EventNotice::NotLive => texts.get_notice_not_live(),
        EventNotice::LiveRefused { refusal, port } => live_refusal_text(texts, refusal, *port),
        EventNotice::LiveEnded(reason) => {
            use crate::features::live::logic::Reason as R;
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

/// Why Go live did not start a live (direct link FR-033).
fn live_refusal_text(texts: &Texts<'_>, refusal: &crate::features::live::logic::Refusal, port: u16) -> SharedString {
    use crate::features::live::logic::Refusal as R;
    match refusal {
        R::PortInUse | R::PortRefused => texts.invoke_live_port_unavailable(port.to_string().into()),
        R::NoSource => texts.get_live_no_source(),
        R::EncoderFailed => texts.get_recording_encoder_failed(),
        R::Other(reason) => texts.invoke_live_not_started(reason.as_str().into()),
    }
}

/// "Recording saved: <file>", then " · " and the reason when it ended by itself, then " · Source
/// missing for 2 min 10 s" when it was (FR-013a, FR-032).
fn saved_text(texts: &Texts<'_>, saved: &crate::features::recording::logic::Saved) -> SharedString {
    use crate::features::recording::logic::Reason as R;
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
        let time = crate::features::recording::logic::missing_text(saved.missing);
        parts.push(texts.invoke_recording_source_missing(time.into()));
    }
    parts.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" · ").into()
}

/// Why Start was refused (recording edge cases).
fn refusal_text(texts: &Texts<'_>, refusal: &crate::features::recording::logic::Refusal) -> SharedString {
    use crate::features::recording::logic::Refusal as R;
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
fn error_text(texts: &Texts<'_>, error: &RecordError) -> SharedString {
    match error {
        RecordError::DiskFull => texts.get_recording_disk_full(),
        RecordError::NotWritable => texts.get_recording_folder_not_writable(),
        RecordError::EncoderFailed(_) | RecordError::Other(_) => texts.get_recording_error(),
    }
}

/// Why a screenshot was not saved or not taken, in a few words.
fn reason_text(reason: Reason, texts: &Texts<'_>) -> SharedString {
    match reason {
        Reason::FolderNotFound => texts.get_screenshot_folder_not_found(),
        Reason::NoPermission => texts.get_screenshot_no_permission(),
        Reason::DiskFull => texts.get_screenshot_disk_full(),
        Reason::WriteError => texts.get_screenshot_write_error(),
        Reason::ImageError => texts.get_screenshot_image_error(),
    }
}

/// The button's label in the current language.
pub fn action_label(action: &NoticeAction, texts: &Texts<'_>) -> SharedString {
    match action {
        NoticeAction::Open(_) => texts.get_notice_open(),
        NoticeAction::Show(_) => texts.get_notice_show(),
        NoticeAction::Settings | NoticeAction::RecordingFolder | NoticeAction::LiveSettings => {
            texts.get_notice_settings()
        }
        NoticeAction::RecordSource | NoticeAction::LiveSource => texts.get_notice_choose_source(),
        NoticeAction::RetryRecording | NoticeAction::RetryLive => texts.get_try_again(),
    }
}
