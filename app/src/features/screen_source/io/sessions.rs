//! The screen hub's backend (direct link T045, research R12): [`capture::ScreenSession`]s for
//! screens and windows (Windows), numbered from the app's shared counter, their events and first
//! frame sent to the event loop as the screen source's [`Event::Screen`] and [`Event::Frame`].
//!
//! On Windows 11 24H2 and later a session is fed by the platform's own Windows Graphics Capture at
//! the screen's full rate (direct link FR-043, research R21); before, a screen goes through DXGI
//! desktop duplication and a window through GStreamer's Windows Graphics Capture (about 60 a
//! second). The full-rate capture works on the encoder's graphics card; the other two on the ones
//! Windows and GStreamer give (compatibility FR-004, research R3). A screen whose full-rate capture fails to start opens through desktop duplication
//! (hardening FR-007, research R5).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use capture::{FedSource, ScreenEvent, ScreenSession, ScreenSource, Tap};
use platform::capture::{GpuCapture, GpuDevice, GpuTarget};

use crate::features::screen_source::logic::Event;
use crate::features::view::ViewSink;
use crate::services::screens::{Backend, Size, Source};
use crate::services::sources::Numbers;

/// What a consumer's tap does: feed its pipeline, or give **View in preview** its
/// frames (`ScreenSession::view`).
#[derive(Clone)]
pub enum OnBuffer {
    Feed(crate::services::sources::OnBuffer),
    View(ViewSink),
}

/// An open session.
pub struct Opened {
    session: ScreenSession,
    number: u64,
    /// A feed tap saw a frame: the first sends [`Event::Frame`].
    framed: Arc<AtomicBool>,
}

pub struct ScreenSessions {
    proxy: crate::core::Proxy,
    numbers: Numbers,
}

impl ScreenSessions {
    pub fn new(proxy: crate::core::Proxy, numbers: Numbers) -> Self {
        Self { proxy, numbers }
    }
}

impl Backend for ScreenSessions {
    type Session = Opened;
    type Tap = Tap;
    type OnBuffer = OnBuffer;

    fn number(&mut self) -> u64 {
        self.numbers.next()
    }

    fn open(&mut self, source: &Source, size: Size, card: Option<i64>, number: u64) -> Opened {
        let events = self.proxy.clone();
        let on_event = move |event: ScreenEvent| {
            let _ = events.send_event(Event::Screen { number, event });
        };
        let session = if GpuCapture::full_rate() {
            let target = match *source {
                Source::Monitor { handle, .. } => GpuTarget::Monitor { handle },
                Source::Window { handle, title_bar } => GpuTarget::Window { handle, title_bar },
            };
            let fps = size.fps;
            ScreenSession::open_fed(size.width, size.height, fps, number, on_event, move || {
                let device = GpuDevice::new(card)?;
                log::info!("screens: session {number} captures on card {:#x}", device.card());
                Ok(FedSource::new(device.context(), move |feed| {
                    let ended = feed.clone();
                    let capture = GpuCapture::start(
                        device,
                        target,
                        fps,
                        move |buffer, size, arrived| feed.push(buffer, size, arrived),
                        move || ended.end(),
                    )?;
                    Ok(Box::new(capture) as Box<dyn Send>)
                }))
            })
        } else {
            let source = match *source {
                Source::Monitor { handle, .. } => ScreenSource::Duplication { handle },
                Source::Window { handle, title_bar } => ScreenSource::Window { handle, title_bar },
            };
            ScreenSession::open(source, size.width, size.height, size.fps, number, on_event)
        };
        Opened {
            session,
            number,
            framed: Arc::new(AtomicBool::new(false)),
        }
    }

    fn has_fallback(&self, source: &Source) -> bool {
        matches!(source, Source::Monitor { .. }) && GpuCapture::full_rate()
    }

    fn open_fallback(&mut self, source: &Source, size: Size, number: u64) -> Option<Opened> {
        let Source::Monitor { handle, .. } = *source else {
            return None;
        };
        if !GpuCapture::full_rate() {
            return None;
        }
        let events = self.proxy.clone();
        let on_event = move |event: ScreenEvent| {
            let _ = events.send_event(Event::Screen { number, event });
        };
        let source = ScreenSource::Duplication { handle };
        Some(Opened {
            session: ScreenSession::open(source, size.width, size.height, size.fps, number, on_event),
            number,
            framed: Arc::new(AtomicBool::new(false)),
        })
    }

    fn close(&mut self, opened: Opened) {
        opened.session.close();
    }

    fn tap(&mut self, opened: &Opened, depth: u32, on_buffer: OnBuffer) -> Tap {
        match on_buffer {
            OnBuffer::Feed(on_buffer) => {
                let (framed, proxy, number) = (Arc::clone(&opened.framed), self.proxy.clone(), opened.number);
                opened.session.tap(depth, move |buffer, captured| {
                    if !framed.swap(true, Ordering::SeqCst) {
                        let _ = proxy.send_event(Event::Frame { number });
                    }
                    on_buffer(buffer, captured);
                })
            }
            OnBuffer::View(sink) => opened.session.view(move |frame| sink(frame)),
        }
    }

    fn dropped(&self, tap: &Tap) -> u64 {
        tap.dropped()
    }

    fn window_state(&self, handle: u64) -> Option<platform::capture::WindowState> {
        platform::capture::window_state(handle)
    }

    fn monitor(&self, path: &str) -> Option<u64> {
        platform::capture::screens()
            .into_iter()
            .find(|s| s.path == path)
            .map(|s| s.handle)
    }
}
