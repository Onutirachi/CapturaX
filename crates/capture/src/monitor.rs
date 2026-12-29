//! The device monitor (research R1), ported from the stack spike's `capture/src/devices.rs`: one
//! `gst::DeviceMonitor` on `Video/Source` for the app's lifetime, its add and remove messages
//! read on a thread of its own.
//!
//! Only one `gst::DeviceMonitor` may exist while it runs: GStreamer shares one provider per
//! factory in the process, and a second monitor takes the provider's bus sync handler, then
//! clears it when dropped, so the running monitor never hears an add or remove again (T044,
//! `gst_device_provider_factory_get` and `gst_device_monitor_remove_provider` in GStreamer core).
//! Every read of the list goes through the running monitor ([`listed_now`]).

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use gst::prelude::*;

use crate::Unavailable;
use crate::device::{self, Device};
use crate::mode::{self, Signal};

/// The running monitor, for [`listed_now`].
static RUNNING: Mutex<Option<gst::DeviceMonitor>> = Mutex::new(None);

/// The devices the system reported removed and not added since.
pub(crate) static DEPARTED: Departed = Departed::new();

/// Which devices left, for a session's error to wait for (reliability FR-006, research R2).
pub(crate) struct Departed {
    ids: Mutex<BTreeSet<String>>,
    changed: Condvar,
}

impl Departed {
    const fn new() -> Self {
        Self {
            ids: Mutex::new(BTreeSet::new()),
            changed: Condvar::new(),
        }
    }

    pub(crate) fn removed(&self, id: &str) {
        let mut ids = self.ids.lock().unwrap_or_else(PoisonError::into_inner);
        ids.insert(id.to_string());
        self.changed.notify_all();
    }

    fn added(&self, id: &str) {
        self.ids.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }

    /// Waits until the device `id` is reported removed, `limit` at most; at once when it already
    /// was. Returns whether it was.
    pub(crate) fn wait(&self, id: &str, limit: Duration) -> bool {
        let ids = self.ids.lock().unwrap_or_else(PoisonError::into_inner);
        let (ids, _) = self
            .changed
            .wait_timeout_while(ids, limit, |ids| !ids.contains(id))
            .unwrap_or_else(PoisonError::into_inner);
        ids.contains(id)
    }
}

/// What the monitor reports.
#[derive(Debug, Clone, PartialEq)]
pub enum MonitorEvent {
    /// The devices present at start; sent once, before any other event.
    Listed(Vec<Device>),
    Added(Device),
    /// The id of a device that left.
    Removed(String),
}

/// Reads the format a camera of the older Windows interface has now, by its id
/// (`platform::camera_current_format()`): this crate makes no OS calls.
pub type ReadSignal = dyn Fn(&str) -> Option<Signal> + Send + Sync;

/// The running device monitor; stops on [`Monitor::stop`] or drop.
pub struct Monitor {
    monitor: gst::DeviceMonitor,
    known: Arc<Mutex<Vec<Device>>>,
    read_signal: Arc<ReadSignal>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Monitor {
    /// Starts the monitor; `on_event` runs on the monitor's thread.
    pub fn start(
        read_signal: impl Fn(&str) -> Option<Signal> + Send + Sync + 'static,
        on_event: impl Fn(MonitorEvent) + Send + 'static,
    ) -> Result<Self, Unavailable> {
        gst::init().map_err(|e| Unavailable(format!("GStreamer: {e}")))?;
        let monitor = gst::DeviceMonitor::new();
        monitor.add_filter(Some("Video/Source"), None);
        // Providers hidden by another one (V4L2 behind PipeWire) are listed too.
        monitor.set_show_all_devices(true);
        monitor
            .start()
            .map_err(|e| Unavailable(format!("device monitor: {e}")))?;
        if let Ok(mut running) = RUNNING.lock() {
            *running = Some(monitor.clone());
        }
        let known = Arc::new(Mutex::new(Vec::new()));
        let read_signal: Arc<ReadSignal> = Arc::new(read_signal);
        let stopping = Arc::new(AtomicBool::new(false));
        let thread = {
            let monitor = monitor.clone();
            let known = Arc::clone(&known);
            let stopping = Arc::clone(&stopping);
            let read_signal = Arc::clone(&read_signal);
            std::thread::Builder::new()
                .name("device-monitor".into())
                .spawn(move || run(&monitor, &known, &*read_signal, &stopping, &on_event))
                .map_err(|e| Unavailable(format!("device monitor thread: {e}")))?
        };
        Ok(Self {
            monitor,
            known,
            read_signal,
            stopping,
            thread: Some(thread),
        })
    }

    /// Reads the device list again on a thread of its own and hands it to `on_listed` (the 3 s
    /// re-read while waiting and the re-read after a session error, research R1): the providers'
    /// list, which each provider keeps by probing again on every device change; the monitor's
    /// list takes it, so a later add or remove of the same device is not reported twice.
    pub fn relist(&self, on_listed: impl FnOnce(Vec<Device>) + Send + 'static) {
        let known = Arc::clone(&self.known);
        let read_signal = Arc::clone(&self.read_signal);
        let spawned = std::thread::Builder::new().name("device-relist".into()).spawn(move || {
            let started = std::time::Instant::now();
            let mut devices = listed_now();
            read_signals(&mut devices, &*read_signal);
            let ids: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
            log::debug!("devices read again in {} ms: {ids:?}", started.elapsed().as_millis());
            if let Ok(mut known) = known.lock() {
                known.clone_from(&devices);
            }
            on_listed(devices);
        });
        if let Err(err) = spawned {
            log::error!("device re-read thread: {err}");
        }
    }

    /// Stops the thread and the monitor; idempotent.
    pub fn stop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                log::error!("device monitor thread panicked");
            }
            self.monitor.stop();
            if let Ok(mut running) = RUNNING.lock() {
                *running = None;
            }
            log::info!("device monitor stopped");
        }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(
    monitor: &gst::DeviceMonitor,
    known: &Mutex<Vec<Device>>,
    read_signal: &ReadSignal,
    stopping: &AtomicBool,
    on_event: &dyn Fn(MonitorEvent),
) {
    let mut listed = described(monitor.devices());
    read_signals(&mut listed, read_signal);
    for device in &listed {
        log::info!("device listed: {} ({})", device.name, device.id);
    }
    if let Ok(mut known) = known.lock() {
        known.clone_from(&listed);
    }
    on_event(MonitorEvent::Listed(listed));

    let bus = monitor.bus();
    while !stopping.load(Ordering::SeqCst) {
        let Some(message) = bus.timed_pop(gst::ClockTime::from_mseconds(200)) else {
            continue;
        };
        match message.view() {
            gst::MessageView::DeviceAdded(added) => {
                let Some(mut device) = describe(&added.device()) else {
                    continue;
                };
                DEPARTED.added(&device.id);
                let Ok(mut known) = known.lock() else { continue };
                if device::find(&device.id, &known).is_some() {
                    // Windows re-probes every device on each arrival.
                    log::debug!("device added again, ignored: {}", device.id);
                    continue;
                }
                if device::is_double(&device, &known) {
                    log::debug!("device already listed by the newer interface: {}", device.id);
                    continue;
                }
                read_signals(std::slice::from_mut(&mut device), read_signal);
                // The newer interface's entry takes the place of the older one's.
                let doubles: Vec<String> = known
                    .iter()
                    .filter(|d| device::is_double(d, std::slice::from_ref(&device)))
                    .map(|d| d.id.clone())
                    .collect();
                known.retain(|d| !doubles.contains(&d.id));
                known.push(device);
                device::numbered(&mut known);
                let device = known.last().cloned().expect("just pushed");
                drop(known);
                log::info!("device added: {} ({})", device.name, device.id);
                for id in doubles {
                    log::info!("device now listed by the newer interface: {id}");
                    on_event(MonitorEvent::Removed(id));
                }
                on_event(MonitorEvent::Added(device));
            }
            gst::MessageView::DeviceRemoved(removed) => {
                let gone = removed.device();
                if !device::is_preferred(&gone) {
                    continue;
                }
                let Some(id) = device::identity(&device::properties(&gone)) else {
                    continue;
                };
                // Before `known`, which a re-read may already have without it.
                DEPARTED.removed(&id);
                let Ok(mut known) = known.lock() else { continue };
                let before = known.len();
                known.retain(|d| d.id != id);
                if known.len() == before {
                    continue;
                }
                device::numbered(&mut known);
                drop(known);
                log::info!("device removed: {id}");
                on_event(MonitorEvent::Removed(id));
            }
            _ => {}
        }
    }
}

/// The devices the providers list now: from the running monitor, else from a monitor of its own
/// (none runs, for example in tests); never a second monitor beside a running one (module docs).
pub(crate) fn listed_now() -> Vec<Device> {
    let running = RUNNING.lock().ok().and_then(|r| r.clone());
    if let Some(monitor) = running {
        return described(monitor.devices());
    }
    let monitor = gst::DeviceMonitor::new();
    monitor.add_filter(Some("Video/Source"), None);
    monitor.set_show_all_devices(true);
    described(monitor.devices())
}

/// Reads the current format of each camera of the older Windows interface; kept only when it is one
/// of the modes the camera lists.
fn read_signals(devices: &mut [Device], read_signal: &ReadSignal) {
    for device in devices.iter_mut().filter(|d| device::is_older_interface(&d.id)) {
        device.signal = read_signal(&device.id)
            .filter(|signal| mode::resolve(&mode::ModeChoice::AutoSource, &device.modes, Some(*signal)).is_some());
        log::debug!("{} is now in {:?}", device.name, device.signal);
    }
}

/// The preferred devices among those listed, each once, numbered.
fn described(devices: impl IntoIterator<Item = gst::Device>) -> Vec<Device> {
    let mut found: Vec<Device> = Vec::new();
    for gst_device in devices {
        if let Some(device) = describe(&gst_device)
            && device::find(&device.id, &found).is_none()
        {
            found.push(device);
        }
    }
    let all = found.clone();
    found.retain(|device| !device::is_double(device, &all));
    device::numbered(&mut found);
    found
}

/// A device description, or `None` when it is not from the preferred provider or has no stable
/// identity.
fn describe(gst_device: &gst::Device) -> Option<Device> {
    if !device::is_preferred(gst_device) {
        return None;
    }
    let props = device::properties(gst_device);
    let name = gst_device.display_name().to_string();
    let Some(id) = device::identity(&props) else {
        log::warn!("device without a stable identity, not listed: {name}");
        return None;
    };
    let api = props.iter().find(|(k, _)| k == "device.api").map(|(_, v)| v.as_str());
    let modes = gst_device
        .caps()
        .map(|caps| {
            let frame_server = api == Some("mediafoundation") && mode::nv12_declared_full(&caps);
            mode::modes_from_caps(&caps, frame_server)
        })
        .unwrap_or_default();
    Some(Device {
        id,
        name: name.clone(),
        base_name: name,
        modes,
        signal: None,
        gst: Some(gst_device.clone()),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn only_an_older_interfaces_listed_format_is_its_signal() {
        let modes = vec![mode::Mode {
            width: 1920,
            height: 1080,
            fps: (30, 1),
            format: mode::Format::Bgrx,
            manual_only: false,
        }];
        let older = Device::described(r"mf:@device:sw:{0}\{1}", "Virtual", modes.clone());
        let newer = Device::described("mf:card", "Card", modes);
        let read = |height: u32| {
            let mut devices = [older.clone(), newer.clone()];
            read_signals(&mut devices, &move |_| {
                Some(Signal {
                    width: 1920,
                    height,
                    fps: (10_000_000, 333_333),
                })
            });
            devices
        };
        let [older, newer] = read(1080);
        let choice = mode::default_choice(older.signal, &older.modes);
        assert_eq!(choice, mode::ModeChoice::AutoSource);
        assert!(mode::resolve(&choice, &older.modes, older.signal).is_some());
        assert_eq!(newer.signal, None);
        assert_eq!(read(720)[0].signal, None, "not a mode it lists");
    }

    #[test]
    fn a_removal_before_the_wait_ends_it_at_once() {
        let departed = Departed::new();
        departed.removed("card");
        let started = Instant::now();
        assert!(departed.wait("card", LONG));
        assert!(started.elapsed() < LONG / 2);
    }

    #[test]
    fn a_removal_during_the_wait_ends_it() {
        let departed = Departed::new();
        let started = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                departed.removed("webcam");
                departed.removed("card");
            });
            assert!(departed.wait("card", LONG));
        });
        assert!(started.elapsed() < LONG / 2);
    }

    #[test]
    fn a_removal_after_the_wait_is_kept_for_the_next() {
        let departed = Departed::new();
        let limit = Duration::from_millis(50);
        let started = Instant::now();
        departed.removed("webcam");
        assert!(!departed.wait("card", limit), "another device's does not count");
        assert!(started.elapsed() >= limit);
        departed.removed("card");
        assert!(departed.wait("card", Duration::ZERO));
    }

    #[test]
    fn a_device_that_came_back_is_not_departed() {
        let departed = Departed::new();
        departed.removed("card");
        departed.added("card");
        assert!(!departed.wait("card", Duration::ZERO));
    }
}
