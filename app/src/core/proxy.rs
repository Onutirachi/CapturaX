//! The way into the main loop from callbacks and other threads: winit's proxy, carrying [`Msg`].

use winit::event_loop::EventLoopProxy;

use super::Msg;

/// Sends a [`Msg`] to the main loop, which wakes and hands it to the router. Anything that
/// converts into a `Msg` (today's `UserEvent` too) may be sent.
#[derive(Debug, Clone)]
pub struct Proxy(EventLoopProxy<Msg>);

impl Proxy {
    pub fn new(proxy: EventLoopProxy<Msg>) -> Self {
        Self(proxy)
    }

    /// Queues `msg` for the main loop; an error once the loop has ended.
    pub fn send_event(&self, msg: impl Into<Msg>) -> Result<(), Closed> {
        self.0.send_event(msg.into()).map_err(|_| Closed)
    }
}

/// The main loop has ended: the message was dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed;
