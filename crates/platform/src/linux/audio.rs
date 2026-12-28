//! Audio devices and streams on Linux (PipeWire; preview audio research R3, R5, R6). The monitor
//! is a watcher of the `pipewire` thread ([`super::pipewire`]) and the session is two streams on it;
//! both only send it commands, so no call here waits for a device (research R9).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::pipewire::{self, Command, Sides};
use crate::audio::{AudioError, OnAudioEvent, OnSessionEvent, Samples, SessionEvent, SessionRequest, Side};

/// The running monitor: a watcher of the `pipewire` thread, removed when this is dropped.
pub(crate) struct Monitor {
    watcher: u64,
}

impl Monitor {
    /// Starts the `pipewire` thread when it is not running, without waiting for its connection to
    /// PipeWire; the first list follows as an event once there is one.
    pub(crate) fn start(on_event: OnAudioEvent) -> Result<Self, AudioError> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let watcher = NEXT.fetch_add(1, Ordering::Relaxed);
        pipewire::send(Command::Watch(watcher, on_event))?;
        Ok(Self { watcher })
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        pipewire::post(Command::Unwatch(self.watcher));
    }
}

/// A bus path as research R5 compares it: a USB path without its trailing `:<n>.<n>` (the
/// interface, which differs between a device's video and audio); other paths (a PCI function such
/// as `pci-0000:00:1f.3`) are kept whole.
pub(super) fn usb_key(bus_path: &str) -> &str {
    let Some((head, tail)) = bus_path.rsplit_once(':') else {
        return bus_path;
    };
    let is_interface = tail
        .split_once('.')
        .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()));
    if is_interface && head.contains("-usb-") {
        head
    } else {
        bus_path
    }
}

/// The key of a V4L2 device, from the bus path its id ends with
/// (`v4l2:<vid>:<pid>:<serial>@<bus path>`). None for other ids.
pub(crate) fn video_link(video_id: &str) -> Option<String> {
    let (_, bus_path) = video_id.strip_prefix("v4l2:")?.rsplit_once('@')?;
    (!bus_path.is_empty()).then(|| usb_key(bus_path).to_owned())
}

/// Every Linux with PipeWire captures the apps' sound.
pub(crate) fn app_sound() -> bool {
    true
}

/// A System or app capture (recording T050, research R11): the `pipewire` thread's own sink with
/// the apps' ports linked to it, recorded as one stream. An app's capture is one part (the sink
/// sums its nodes), as the recorder takes an app in parts on every system.
pub(crate) struct Loopback {
    number: u64,
}

impl Loopback {
    pub(crate) fn open(
        target: crate::audio::CaptureTarget,
        samples: Arc<dyn crate::audio::CaptureSamples>,
        on_event: Arc<dyn Fn(crate::audio::CaptureEvent) + Send + Sync>,
    ) -> Result<Self, AudioError> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let (rule, part) = match target {
            crate::audio::CaptureTarget::System { exclude } => (super::apps::Rule::System(exclude), 0),
            crate::audio::CaptureTarget::App(key) => (super::apps::Rule::App(key), 1),
            crate::audio::CaptureTarget::Input(_) => return Err(AudioError::Unsupported),
        };
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        pipewire::send(Command::OpenLoop {
            number,
            rule,
            part,
            samples,
            on_event,
        })?;
        Ok(Self { number })
    }

    pub(crate) fn close(&self) {
        pipewire::post(Command::CloseLoop(self.number));
    }
}

/// A session on the `pipewire` thread: two streams there, known by a number of the thread's own.
/// The app numbers its sessions per owner (the preview's audio, the app's sounds, the recording's
/// inputs), each from 1, while the thread keeps every session in one list: with the caller's
/// numbers a recording's microphone replaced the preview's audio (recording, the Linux block).
/// The events carry the caller's number back.
pub(crate) struct Session {
    /// The `pipewire` thread's key.
    number: u64,
    /// The caller's number, carried by the events it gets.
    own: u64,
    on_event: OnSessionEvent,
    /// The `pipewire` thread took the session; false when the thread could not run.
    sent: bool,
    sides: Sides,
}

impl Session {
    pub(crate) fn open(request: SessionRequest, samples: Arc<dyn Samples>, on_event: OnSessionEvent) -> Self {
        Self::start(Sides::of(&request), request, samples, on_event)
    }

    /// An input alone (recording research R12).
    pub(crate) fn open_input(number: u64, input: String, samples: Arc<dyn Samples>, on_event: OnSessionEvent) -> Self {
        let request = SessionRequest {
            number,
            input: Some(input),
            output: None,
            input_exclusive: false,
            output_exclusive: false,
        };
        Self::start(Sides::InputOnly, request, samples, on_event)
    }

    fn start(sides: Sides, mut request: SessionRequest, samples: Arc<dyn Samples>, on_event: OnSessionEvent) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let own = request.number;
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        request.number = number;
        let caller = Arc::clone(&on_event);
        let command = Command::Open {
            sides,
            request,
            samples,
            on_event: Arc::new(move |event| caller(renumbered(event, own))),
        };
        let mut session = Self {
            number,
            own,
            on_event,
            sent: true,
            sides,
        };
        if let Err(error) = pipewire::send(command) {
            session.sent = false;
            session.report(
                sides
                    .list()
                    .iter()
                    .map(|&side| SessionEvent::Error {
                        number: own,
                        side,
                        error: error.clone(),
                    })
                    .collect(),
            );
        }
        session
    }

    /// The exclusive flag is ignored: PipeWire has no such mode.
    pub(crate) fn reopen_input(&self, input: String, _exclusive: bool) {
        if self.sides.has(Side::Input) {
            self.reopen(Side::Input, Some(input));
        }
    }

    pub(crate) fn reopen_output(&self, output: Option<String>, _exclusive: bool) {
        if self.sides.has(Side::Output) {
            self.reopen(Side::Output, output);
        }
    }

    pub(crate) fn close(&self) {
        if self.sent {
            pipewire::post(Command::Close(self.number));
        } else {
            self.report(vec![SessionEvent::Closed { number: self.own }]);
        }
    }

    fn reopen(&self, side: Side, target: Option<String>) {
        if self.sent {
            pipewire::post(Command::Reopen {
                number: self.number,
                side,
                target,
            });
        } else {
            let error = AudioError::Failed("PipeWire is not running".into());
            self.report(vec![SessionEvent::Error {
                number: self.own,
                side,
                error,
            }]);
        }
    }

    /// Reports from another thread, as the `pipewire` thread would; for a session it never took.
    fn report(&self, events: Vec<SessionEvent>) {
        let on_event = Arc::clone(&self.on_event);
        std::thread::spawn(move || events.into_iter().for_each(|event| on_event(event)));
    }
}

/// `event` with the caller's session number in place of the `pipewire` thread's.
fn renumbered(event: SessionEvent, own: u64) -> SessionEvent {
    match event {
        SessionEvent::Opened {
            side,
            mode,
            format,
            period_ms,
            reported_latency_ms,
            ..
        } => SessionEvent::Opened {
            number: own,
            side,
            mode,
            format,
            period_ms,
            reported_latency_ms,
        },
        SessionEvent::Error { side, error, .. } => SessionEvent::Error {
            number: own,
            side,
            error,
        },
        SessionEvent::Closed { .. } => SessionEvent::Closed { number: own },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_usb_interface_suffix_is_removed() {
        assert_eq!(usb_key("pci-0000:03:00.0-usb-0:3:1.2"), "pci-0000:03:00.0-usb-0:3");
        assert_eq!(usb_key("pci-0000:03:00.0-usb-0:3"), "pci-0000:03:00.0-usb-0:3");
        assert_eq!(usb_key("pci-0000:00:1f.3"), "pci-0000:00:1f.3");
        assert_eq!(usb_key("platform-snd_aloop.0"), "platform-snd_aloop.0");
    }

    #[test]
    fn a_video_and_its_audio_give_one_key() {
        // The ezcap on CachyOS (measurements/pairing.md): video interface 1.0, audio 1.2.
        let video = video_link("v4l2:32ed:3201:ezcap_ezcap_Live_GAMER_ULTRA_00000001@pci-0000:03:00.0-usb-0:3:1.0");
        assert_eq!(video.as_deref(), Some(usb_key("pci-0000:03:00.0-usb-0:3:1.2")));
    }

    #[test]
    fn events_carry_the_callers_number_back() {
        let error = AudioError::Failed("gone".into());
        assert_eq!(
            renumbered(
                SessionEvent::Error {
                    number: 41,
                    side: Side::Input,
                    error: error.clone()
                },
                1
            ),
            SessionEvent::Error {
                number: 1,
                side: Side::Input,
                error
            }
        );
        assert_eq!(
            renumbered(SessionEvent::Closed { number: 41 }, 2),
            SessionEvent::Closed { number: 2 }
        );
    }

    #[test]
    fn only_v4l2_ids_have_a_video_link() {
        assert_eq!(video_link("mf:usb#vid_32ed&pid_3201"), None);
        assert_eq!(video_link("v4l2:32ed:3201:x"), None);
        assert_eq!(video_link("v4l2:32ed:3201:x@"), None);
        assert_eq!(video_link("test"), None);
    }
}
