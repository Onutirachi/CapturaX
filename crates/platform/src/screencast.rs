//! The system's screen sharing portal (recording research R9, contracts/platform.md "Screen
//! sharing portal"): on Linux the user picks a screen or a window in the system's own picker, and
//! the portal hands back a PipeWire stream. Windows lists screens and windows itself
//! ([`crate::capture`]), so there [`ScreenCast::available`] is false and [`ScreenCast::start`]
//! reports [`CastEvent::Unavailable`].
//!
//! [`ScreenCast::start`] returns at once: the portal's calls and the picker run on a
//! `screencast` thread, and every outcome comes back through the callback.

#[cfg(target_os = "linux")]
use std::os::fd::OwnedFd;

#[cfg(target_os = "linux")]
use crate::os::screencast as imp;

/// What the user picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastKind {
    Monitor,
    Window,
}

/// A running cast: the PipeWire remote to capture it from (`pipewiresrc fd=<fd> path=<node>`).
#[derive(Debug)]
pub struct Cast {
    /// The PipeWire remote the portal opened for this session (`OpenPipeWireRemote`).
    #[cfg(target_os = "linux")]
    pub fd: OwnedFd,
    /// The stream's PipeWire node.
    pub node: u32,
    pub kind: CastKind,
    /// The source's name; empty when the portal gives none (KDE's and GNOME's give none today).
    pub name: String,
    /// The stream's size as the portal reports it, physical pixels; 0 when it gives none.
    pub width: u32,
    pub height: u32,
}

impl Cast {
    /// The PipeWire remote's raw descriptor, for `capture::ScreenSource::Portal` (the cast keeps
    /// it open); -1 where there is no portal.
    pub fn raw_fd(&self) -> i32 {
        #[cfg(target_os = "linux")]
        return std::os::fd::AsRawFd::as_raw_fd(&self.fd);
        #[cfg(windows)]
        -1
    }
}

#[derive(Debug)]
pub enum CastEvent {
    /// The picker was answered (or skipped with a valid token); `token` replaces the saved one.
    Started {
        cast: Cast,
        token: Option<String>,
    },
    /// The user closed the picker without a choice.
    Cancelled,
    /// The system stopped the sharing (its indicator), or the portal ended the session.
    Closed,
    /// No ScreenCast portal (degraded state, research R9).
    Unavailable,
    Failed(String),
}

/// One portal session: the picker, then the stream until [`ScreenCast::close`] or the system's
/// stop. Dropping it closes it.
pub struct ScreenCast {
    #[cfg(target_os = "linux")]
    inner: imp::ScreenCast,
}

impl ScreenCast {
    /// Whether the desktop has a ScreenCast portal that shares screens or windows. Asks the
    /// session bus (a few milliseconds); always false on Windows.
    pub fn available() -> bool {
        #[cfg(target_os = "linux")]
        return imp::available();
        #[cfg(windows)]
        false
    }

    /// Opens the picker (`token` None or stale) or restores the saved source. The callback runs
    /// on the `screencast` thread (on Windows at once, on the caller's thread, with
    /// [`CastEvent::Unavailable`]); it must not call [`ScreenCast::close`].
    pub fn start(token: Option<String>, on_event: impl Fn(CastEvent) + Send + Sync + 'static) -> ScreenCast {
        #[cfg(target_os = "linux")]
        return ScreenCast {
            inner: imp::ScreenCast::start(token, Box::new(on_event)),
        };
        #[cfg(windows)]
        {
            let _ = token;
            on_event(CastEvent::Unavailable);
            ScreenCast {}
        }
    }

    /// Closes the portal session (the stream ends) and answers the picker if it is still open.
    /// No event comes after it returns, but one already being delivered may finish.
    pub fn close(&mut self) {
        #[cfg(target_os = "linux")]
        self.inner.close();
    }
}

impl Drop for ScreenCast {
    fn drop(&mut self) {
        self.close();
    }
}

/// The portal's source type bits (`AvailableSourceTypes`, `types`).
pub(crate) const MONITOR: u32 = 1;
pub(crate) const WINDOW: u32 = 2;
/// The portal's cursor mode bits (`AvailableCursorModes`, `cursor_mode`).
pub(crate) const CURSOR_EMBEDDED: u32 = 2;
/// Remember the choice until the user revokes it (`persist_mode`).
pub(crate) const PERSIST_UNTIL_REVOKED: u32 = 2;

/// What `SelectSources` asks for, from the portal's version and what it offers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "used by the Linux portal")
)]
pub(crate) struct Selection {
    /// Screens and windows, as far as the portal has them.
    pub types: u32,
    /// The cursor drawn into the frames (FR-011); None when the portal cannot.
    pub cursor_mode: Option<u32>,
    /// `persist_mode` and the saved token: version 4 and later only.
    pub persist: Option<(u32, Option<String>)>,
}

/// The selection for a portal of `version` offering `source_types` and `cursor_modes`; None when
/// it offers neither screens nor windows. An empty token counts as none.
#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "used by the Linux portal")
)]
pub(crate) fn selection(
    version: u32,
    source_types: u32,
    cursor_modes: u32,
    token: Option<String>,
) -> Option<Selection> {
    let types = source_types & (MONITOR | WINDOW);
    if types == 0 {
        return None;
    }
    // Before version 2 the portal had no cursor modes; it draws the cursor as it likes.
    let cursor_mode = (version >= 2 && cursor_modes & CURSOR_EMBEDDED != 0).then_some(CURSOR_EMBEDDED);
    let persist = (version >= 4).then(|| (PERSIST_UNTIL_REVOKED, token.filter(|token| !token.is_empty())));
    Some(Selection {
        types,
        cursor_mode,
        persist,
    })
}

/// The stream of what the user picked. We ask for one and a right portal gives one; KDE's before Plasma 5.24.6 gave
/// every running cast's, the newest last, as OBS's `screencast-portal.c` also handles.
#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "used by the Linux portal")
)]
pub(crate) fn chosen<T>(mut streams: Vec<T>) -> Option<T> {
    if streams.len() > 1 {
        log::warn!(
            "screencast: the portal gave {} streams; the last one is used",
            streams.len()
        );
    }
    streams.pop()
}

/// The kind of a stream from its `source_type` (a virtual screen counts as a screen; a portal
/// that does not say is taken as a screen).
#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "used by the Linux portal")
)]
pub(crate) fn kind_of(source_type: Option<u32>) -> CastKind {
    match source_type {
        Some(WINDOW) => CastKind::Window,
        _ => CastKind::Monitor,
    }
}

/// A stream's size from its `size` property; 0 × 0 when missing or not positive.
#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "used by the Linux portal")
)]
pub(crate) fn size_of(size: Option<(i32, i32)>) -> (u32, u32) {
    match size {
        Some((width, height)) if width > 0 && height > 0 => (width as u32, height as u32),
        _ => (0, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A virtual screen the portal makes for the cast.
    const VIRTUAL: u32 = 4;

    #[test]
    fn selection_asks_screens_and_windows_with_the_cursor_and_the_token() {
        let picked = selection(5, MONITOR | WINDOW | VIRTUAL, 1 | 2 | 4, Some("abc".into())).unwrap();
        assert_eq!(picked.types, MONITOR | WINDOW);
        assert_eq!(picked.cursor_mode, Some(CURSOR_EMBEDDED));
        assert_eq!(picked.persist, Some((PERSIST_UNTIL_REVOKED, Some("abc".into()))));
    }

    #[test]
    fn selection_keeps_to_what_the_portal_offers() {
        assert_eq!(selection(5, MONITOR, 1, None).unwrap().types, MONITOR);
        assert_eq!(selection(5, WINDOW | VIRTUAL, 1, None).unwrap().types, WINDOW);
        assert_eq!(selection(5, VIRTUAL, 7, None), None);
        assert_eq!(selection(5, 0, 7, None), None);
        // Hidden or metadata only: the portal's default, not a mode it lacks.
        assert_eq!(selection(5, MONITOR, 1 | 4, None).unwrap().cursor_mode, None);
    }

    #[test]
    fn old_portals_get_no_cursor_mode_nor_persistence() {
        let first = selection(1, MONITOR | WINDOW, 7, Some("abc".into())).unwrap();
        assert_eq!(first.cursor_mode, None);
        assert_eq!(first.persist, None);
        let third = selection(3, MONITOR | WINDOW, 7, Some("abc".into())).unwrap();
        assert_eq!(third.cursor_mode, Some(CURSOR_EMBEDDED));
        assert_eq!(third.persist, None);
    }

    #[test]
    fn an_empty_token_is_no_token() {
        let picked = selection(4, MONITOR, 2, Some(String::new())).unwrap();
        assert_eq!(picked.persist, Some((PERSIST_UNTIL_REVOKED, None)));
    }

    #[test]
    fn the_last_of_several_streams_is_the_one_picked() {
        // The order is that of KDE's code at v5.24.5, not an answer recorded from it.
        assert_eq!(chosen(vec!["the recording's", "the live's"]), Some("the live's"));
        assert_eq!(chosen(vec!["the only one"]), Some("the only one"));
        assert_eq!(chosen::<&str>(Vec::new()), None);
    }

    #[test]
    fn streams_read_their_kind_and_size() {
        assert_eq!(kind_of(Some(MONITOR)), CastKind::Monitor);
        assert_eq!(kind_of(Some(WINDOW)), CastKind::Window);
        assert_eq!(kind_of(Some(VIRTUAL)), CastKind::Monitor);
        assert_eq!(kind_of(None), CastKind::Monitor);
        assert_eq!(size_of(Some((1920, 1080))), (1920, 1080));
        assert_eq!(size_of(Some((0, 1080))), (0, 0));
        assert_eq!(size_of(Some((-1, -1))), (0, 0));
        assert_eq!(size_of(None), (0, 0));
    }

    #[cfg(windows)]
    #[test]
    fn windows_has_no_portal() {
        use std::sync::{Arc, Mutex};
        assert!(!ScreenCast::available());
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = events.clone();
        let mut cast = ScreenCast::start(Some("abc".into()), move |event| seen.lock().unwrap().push(event));
        cast.close();
        let events = events.lock().unwrap();
        assert!(matches!(events.as_slice(), [CastEvent::Unavailable]));
    }
}
