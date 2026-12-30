//! The screen hub's backend (direct link T045, research R12): [`capture::ScreenSession`]s for
//! screens and windows (Windows), numbered from the app's shared counter, their events and first
//! frame sent to the event loop as the screen source's [`Event::Screen`] and [`Event::Frame`].
//!
//! A session is fed by the platform's own Windows Graphics Capture: a window on every Windows, for its
//! pointer to follow its app being in front (source fixes FR-010, research R11), a screen on Windows 11
//! 24H2 and later, at its full rate (direct link FR-043, research R21); before, a screen goes through
//! DXGI desktop duplication, as the other gives about 60 a second. Our own capture works on the
//! encoder's graphics card; GStreamer's on the ones Windows and GStreamer give (compatibility FR-004,
//! research R3). A capture that fails to start opens the other way, once ([`other_way`], compatibility
//! FR-005, research R4).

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

/// How a source is opened first.
#[derive(Debug, PartialEq, Eq)]
enum Way {
    /// The platform's own Windows Graphics Capture ([`GpuCapture`]).
    Own(GpuTarget),
    /// GStreamer's capture.
    Gstreamer(ScreenSource),
}

/// The usual way to capture `source`: our own, but desktop duplication for a screen where ours has not
/// its `full_rate`.
fn usual_way(full_rate: bool, source: &Source) -> Way {
    match *source {
        Source::Window { handle, title_bar } => Way::Own(GpuTarget::Window { handle, title_bar }),
        Source::Monitor { handle, .. } if full_rate => Way::Own(GpuTarget::Monitor { handle }),
        Source::Monitor { handle, .. } => Way::Gstreamer(ScreenSource::Duplication { handle }),
    }
}

/// The other way to capture `source` when the usual one fails to start: for a screen, desktop
/// duplication after our own capture and Windows Graphics Capture after desktop duplication; for a
/// window, GStreamer's Windows Graphics Capture (source fixes research R11).
fn other_way(full_rate: bool, source: &Source) -> ScreenSource {
    match *source {
        Source::Window { handle, title_bar } => ScreenSource::Window { handle, title_bar },
        Source::Monitor { handle, .. } if full_rate => ScreenSource::Duplication { handle },
        Source::Monitor { handle, .. } => ScreenSource::Monitor { handle },
    }
}

/// Whether `source` comes at about 60 a second at most: a window where our own capture has that limit
/// (`limited`: before Windows 11 24H2) or through GStreamer's, which always has it, or a screen
/// opened the other way before 24H2.
fn capped(limited: bool, source: &Source, fallback: bool) -> bool {
    match source {
        Source::Window { .. } => limited || fallback,
        Source::Monitor { .. } => limited && fallback,
    }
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
        let fps = size.fps;
        let session = match usual_way(GpuCapture::full_rate(), source) {
            Way::Own(target) => ScreenSession::open_fed(size.width, size.height, fps, number, on_event, move || {
                let device = GpuDevice::new(card)?;
                log::info!("screens: session {number} captures on card {:#x}", device.card());
                Ok(FedSource::new(device.context(), move |feed| {
                    let (ended, told) = (feed.clone(), feed.clone());
                    let capture = GpuCapture::start(
                        device,
                        target,
                        Some(fps),
                        move |buffer, size, arrived| feed.push(buffer, size, arrived),
                        move || ended.end(),
                    )?;
                    if capture.limited() {
                        told.limited();
                    }
                    Ok(Box::new(capture) as Box<dyn Send>)
                }))
            }),
            Way::Gstreamer(source) => ScreenSession::open(source, size.width, size.height, fps, number, on_event),
        };
        Opened {
            session,
            number,
            framed: Arc::new(AtomicBool::new(false)),
        }
    }

    fn capped(&self, source: &Source, fallback: bool) -> bool {
        capped(platform::capture::rate_capped(), source, fallback)
    }

    fn has_fallback(&self, _source: &Source) -> bool {
        true
    }

    fn open_fallback(&mut self, source: &Source, size: Size, number: u64) -> Option<Opened> {
        let source = other_way(GpuCapture::full_rate(), source);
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
    fn a_window_uses_our_own_capture_on_every_windows_and_a_screen_where_it_has_the_full_rate() {
        let (screen, window) = sources();
        let own = || {
            Way::Own(GpuTarget::Window {
                handle: 6,
                title_bar: true,
            })
        };
        assert_eq!(usual_way(true, &window), own());
        assert_eq!(usual_way(false, &window), own());
        assert_eq!(usual_way(true, &screen), Way::Own(GpuTarget::Monitor { handle: 5 }));
        let duplication = ScreenSource::Duplication { handle: 5 };
        assert_eq!(usual_way(false, &screen), Way::Gstreamer(duplication));
    }

    #[test]
    fn each_way_to_capture_has_the_other() {
        let (screen, window) = sources();
        assert_eq!(other_way(true, &screen), ScreenSource::Duplication { handle: 5 });
        assert_eq!(other_way(false, &screen), ScreenSource::Monitor { handle: 5 });
        for full_rate in [true, false] {
            let other = ScreenSource::Window {
                handle: 6,
                title_bar: true,
            };
            assert_eq!(other_way(full_rate, &window), other);
        }
    }

    #[test]
    fn a_window_and_a_screen_opened_the_other_way_are_limited_on_an_older_windows() {
        let (screen, window) = sources();
        for (source, fallback, limited) in [(&screen, false, false), (&screen, true, true), (&window, false, true)] {
            assert_eq!(capped(true, source, fallback), limited);
            assert!(!capped(false, source, fallback));
        }
        // GStreamer's capture of a window has the limit on every Windows.
        assert!(capped(true, &window, true) && capped(false, &window, true));
    }
}
