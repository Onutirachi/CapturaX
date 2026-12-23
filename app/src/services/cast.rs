//! A portal cast handed between executors (direct link research R12): the Screen or window tab
//! opens it, Start or Go live takes it over, and a recording or live that ends hands it back while
//! the tab shows ([`Returned`]). Its events reach the main loop as `UserEvent::Cast`, whose value is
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

/// The portal sessions a recording or a live let go of while still alive, until the panel's tab
/// takes them back (code structure T038): the screen source's executor puts one in, the source
/// tabs' executor takes it out.
#[derive(Default)]
pub struct Returned {
    record: Option<OpenCast>,
    stream: Option<OpenCast>,
}

impl std::fmt::Debug for Returned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Returned")
            .field("record", &self.record.as_ref().map(|open| open.serial))
            .field("stream", &self.stream.as_ref().map(|open| open.serial))
            .finish()
    }
}

impl Returned {
    fn slot(&mut self, panel: Panel) -> &mut Option<OpenCast> {
        match panel {
            Panel::Record => &mut self.record,
            Panel::Stream => &mut self.stream,
        }
    }

    /// Keeps `open` for `panel`'s tab; one not taken back before closes.
    pub fn put(&mut self, panel: Panel, open: OpenCast) {
        if let Some(old) = self.slot(panel).replace(open) {
            old.close();
        }
    }

    /// What `panel`'s tab gets back.
    pub fn take(&mut self, panel: Panel) -> Option<OpenCast> {
        self.slot(panel).take()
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
