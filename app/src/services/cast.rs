//! A portal cast handed between executors (direct link research R12): the Screen or window tab
//! opens it, Start or Go live takes it over, and a recording or live that ends hands it back while
//! the tab shows ([`Handover`]). Its events reach the main loop as `UserEvent::Cast`, whose value is
//! taken once.

use std::sync::{Arc, Mutex};

use platform::screencast::{Cast, ScreenCast};

use crate::panels::Panel;

/// A value handed once through a cloneable event (a portal cast owns its descriptor).
pub struct Handed<T>(Arc<Mutex<Option<T>>>);

impl<T> Clone for Handed<T> {
    fn clone(&self) -> Self {
        Handed(Arc::clone(&self.0))
    }
}

impl<T> Handed<T> {
    pub fn new(value: T) -> Self {
        Handed(Arc::new(Mutex::new(Some(value))))
    }

    /// The value, the first time.
    pub fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Handed<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).fmt(f)
    }
}

/// A portal session with its stream (the remote's descriptor stays open as long as the session).
pub struct OpenCast {
    /// The portal session's number: its events carry it.
    pub serial: u64,
    pub cast: ScreenCast,
    pub stream: Cast,
}

impl OpenCast {
    /// The stream's descriptor, then the portal session.
    pub fn close(self) {
        let OpenCast { mut cast, stream, .. } = self;
        drop(stream);
        cast.close();
    }
}

/// One portal session per panel.
#[derive(Default)]
struct Slots {
    record: Option<OpenCast>,
    stream: Option<OpenCast>,
}

impl Slots {
    fn slot(&mut self, panel: Panel) -> &mut Option<OpenCast> {
        match panel {
            Panel::Record => &mut self.record,
            Panel::Stream => &mut self.stream,
        }
    }

    /// Keeps `open` for `panel`; one not taken before closes.
    fn put(&mut self, panel: Panel, open: OpenCast) {
        if let Some(old) = self.slot(panel).replace(open) {
            old.close();
        }
    }

    fn serials(&self) -> (Option<u64>, Option<u64>) {
        (
            self.record.as_ref().map(|open| open.serial),
            self.stream.as_ref().map(|open| open.serial),
        )
    }
}

/// The portal sessions handed between the panels' tabs and the recording's and the live's screen
/// source (code structure T038): a tab's stream lent for Start or Go live (put in by `App` until the
/// choice moves, taken by the screen source's executor), and one a recording or a live let go of
/// while still alive, until the tab takes it back (put in by the screen source's executor, taken by
/// the source tabs').
#[derive(Default)]
pub struct Handover {
    lent: Slots,
    returned: Slots,
}

impl std::fmt::Debug for Handover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handover")
            .field("lent", &self.lent.serials())
            .field("returned", &self.returned.serials())
            .finish()
    }
}

impl Handover {
    /// Lends `panel`'s stream to the source that holds it next; one not taken before closes.
    pub fn lend(&mut self, panel: Panel, open: OpenCast) {
        self.lent.put(panel, open);
    }

    /// The stream `panel`'s tab lent.
    pub fn borrow(&mut self, panel: Panel) -> Option<OpenCast> {
        self.lent.slot(panel).take()
    }

    /// Keeps `open` for `panel`'s tab; one not taken back before closes.
    pub fn put(&mut self, panel: Panel, open: OpenCast) {
        self.returned.put(panel, open);
    }

    /// What `panel`'s tab gets back.
    pub fn take(&mut self, panel: Panel) -> Option<OpenCast> {
        self.returned.slot(panel).take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handed_value_comes_out_once() {
        let handed = Handed::new(7);
        let copy = handed.clone();
        assert_eq!(copy.take(), Some(7));
        assert_eq!(handed.take(), None);
    }
}
