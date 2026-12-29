//! The screen hub's backend (direct link T045, research R12): [`capture::ScreenSession`]s for
//! screens and windows (Windows), numbered from the app's shared counter, their events and first
//! frame sent to the event loop as the screen source's [`Event::Screen`] and [`Event::Frame`].
//!
//! On Windows 11 24H2 and later a session is fed by the platform's own Windows Graphics Capture at
//! the screen's full rate (direct link FR-043, research R21); before, a screen goes through DXGI
//! desktop duplication and a window through GStreamer's Windows Graphics Capture (about 60 a
//! second). The full-rate capture works on the encoder's graphics card; the other two on the ones
//! Windows and GStreamer give (compatibility FR-004, research R3). A screen whose capture fails to
//! start opens the other way, once ([`other_way`], compatibility FR-005, research R4).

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

/// The other way to capture `source`, a screen, when the usual one fails to start: desktop
/// duplication after the full-rate capture, Windows Graphics Capture after desktop duplication. A
/// window has none.
fn other_way(full_rate: bool, source: &Source) -> Option<ScreenSource> {
    let Source::Monitor { handle, .. } = *source else {
        return None;
    };
    Some(match full_rate {
        true => ScreenSource::Duplication { handle },
        false => ScreenSource::Monitor { handle },
    })
}

/// Whether Windows Graphics Capture at about 60 a second (`limited`: before Windows 11 24H2) gives
/// `source`: a window, or a screen opened the other way.
fn capped(limited: bool, source: &Source, fallback: bool) -> bool {
    limited && (fallback || matches!(source, Source::Window { .. }))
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
                    let (ended, told) = (feed.clone(), feed.clone());
                    let capture = GpuCapture::start(
                        device,
                        target,
                        fps,
                        move |buffer, size, arrived| feed.push(buffer, size, arrived),
                        move || ended.end(),
                    )?;
                    if capture.limited() {
                        told.limited();
                    }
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

    /// Windows Graphics Capture before Windows 11 24H2: a window, or a screen duplication failed on.
    fn capped(&self, source: &Source, fallback: bool) -> bool {
        capped(platform::capture::rate_capped(), source, fallback)
    }

    fn has_fallback(&self, source: &Source) -> bool {
        other_way(GpuCapture::full_rate(), source).is_some()
    }

    fn open_fallback(&mut self, source: &Source, size: Size, number: u64) -> Option<Opened> {
        let source = other_way(GpuCapture::full_rate(), source)?;
        let events = self.proxy.clone();
        let on_event = move |event: ScreenEvent| {
            let _ = events.send_event(Event::Screen { number, event });
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> (Source, Source) {
        let screen = Source::Monitor {
            path: "DISPLAY1".into(),
            handle: 5,
        };
        (
            screen,
            Source::Window {
                handle: 6,
                title_bar: true,
            },
        )
    }

    #[test]
    fn each_way_to_capture_a_screen_has_the_other() {
        let (screen, window) = sources();
        assert_eq!(other_way(true, &screen), Some(ScreenSource::Duplication { handle: 5 }));
        assert_eq!(other_way(false, &screen), Some(ScreenSource::Monitor { handle: 5 }));
        assert_eq!(other_way(true, &window), None);
        assert_eq!(other_way(false, &window), None);
    }

    #[test]
    fn a_window_and_a_screen_opened_the_other_way_are_limited_on_an_older_windows() {
        let (screen, window) = sources();
        for (source, fallback, limited) in [(&screen, false, false), (&screen, true, true), (&window, false, true)] {
            assert_eq!(capped(true, source, fallback), limited);
            assert!(!capped(false, source, fallback));
        }
    }
}
