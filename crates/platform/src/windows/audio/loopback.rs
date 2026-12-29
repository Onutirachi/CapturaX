//! The recording's System and app captures on Windows (recording research R10): one
//! process-loopback stream per app (`ActivateAudioInterfaceAsync` on
//! `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`, `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`),
//! each a **part** the caller sums.
//!
//! A manager thread, `audio-apps`, follows the audio sessions of every active render endpoint
//! (the app watcher's [`Sessions`], woken by `OnSessionCreated`) and the process tree, and keeps
//! one stream for each process [`plan`] picks: a part starts when an app opens a session and ends
//! when its process exits or its session expires. Each stream runs on its own thread,
//! `audio-app`, registered with MMCSS "Pro Audio", and reports `PartAdded` once it delivers and
//! `PartRemoved` when it ends, unless the capture is closing; the manager reports `Closed` after
//! every stream thread ended.
//!
//! Windows' own system sounds (process id 0) cannot be targeted and are in no part (R10's known
//! limit). A stream that fails to open or stops with an error is tried again every
//! [`RETRY_EVERY`], up to [`RETRIES`] times, while its process stays in the plan (hardening
//! FR-012, research R11).
//!
//! A Windows without process loopback ([`app_sound`]) opens no capture (compatibility FR-025).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, ERROR_NOT_SUPPORTED};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient,
    IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVE_FORMAT_PCM, WAVEFORMATEX,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, Interface, Ref, implement};
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

use super::stream::{Event, ProAudio, SHARED_BUFFER_HNS, text};
use super::{Com, format};
use crate::audio::{AudioError, CaptureEvent, CaptureSamples, CaptureTarget, Format, SampleFormat};
use crate::os::apps::{ProcessTable, Sessions, app_root};

/// How long the manager waits between two readings of the sessions' states when nothing wakes it.
const TICK: Duration = Duration::from_millis(500);
/// The endpoints are read again at most this often.
const ENDPOINTS_EVERY: Duration = Duration::from_secs(2);
/// How long a stream waits for its activation.
const ACTIVATION_LIMIT: Duration = Duration::from_secs(2);
/// How long a failed stream waits before it is tried again.
const RETRY_EVERY: Duration = Duration::from_secs(3);
/// How many times a failed stream is tried again.
const RETRIES: u32 = 5;

/// The first Windows build with process loopback, 10 version 2004. Microsoft documents 20348; OBS
/// uses 19041, where it works (compatibility research R9).
const FIRST_BUILD: u32 = 19_041;

/// The last activation was refused as not supported.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// Whether this Windows captures apps: its build has process loopback and the last activation was
/// not refused as not supported.
pub(crate) fn app_sound() -> bool {
    has_loopback(build()) && !REFUSED.load(Ordering::Relaxed)
}

/// Whether Windows build `build` has process loopback; one that could not be read (None) is taken
/// to have it, and an activation tells.
fn has_loopback(build: Option<u32>) -> bool {
    build.is_none_or(|build| build >= FIRST_BUILD)
}

/// This Windows' build, whatever the app's manifest says (`GetVersionEx` answers by it).
fn build() -> Option<u32> {
    static BUILD: OnceLock<Option<u32>> = OnceLock::new();
    *BUILD.get_or_init(|| {
        let mut version = OSVERSIONINFOW {
            dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        // SAFETY: the out pointer is to a local whose size it carries.
        let status = unsafe { RtlGetVersion(&raw mut version) };
        let build = (status >= 0).then_some(version.dwBuildNumber);
        if !has_loopback(build) {
            log::warn!("audio apps: Windows build {build:?} has no process loopback ({FIRST_BUILD} or later)");
        }
        build
    })
}

/// An activation's error; one that says process loopback is not supported is
/// [`AudioError::Unsupported`].
fn activation_error(error: &windows::core::Error) -> AudioError {
    if error.code() == E_NOTIMPL || error.code() == ERROR_NOT_SUPPORTED.to_hresult() {
        AudioError::Unsupported
    } else {
        AudioError::Failed(text(error))
    }
}

/// The processes whose stream failed: tried again every [`RETRY_EVERY`], up to [`RETRIES`] times.
#[derive(Debug, Default)]
struct Retries(HashMap<u32, (u32, Instant)>);

impl Retries {
    /// `pid`'s stream failed at `now`.
    fn failed(&mut self, pid: u32, now: Instant) {
        let (failures, next) = self.0.entry(pid).or_insert((0, now));
        *failures += 1;
        *next = now + RETRY_EVERY;
        if *failures > RETRIES {
            log::warn!("audio app {pid}: no stream after {RETRIES} tries; given up");
        } else {
            log::info!(
                "audio app {pid}: trying again in {} s ({failures} of {RETRIES})",
                RETRY_EVERY.as_secs()
            );
        }
    }

    /// Whether `pid` waits for its next try at `now`, or was given up.
    fn waits(&self, pid: u32, now: Instant) -> bool {
        self.0
            .get(&pid)
            .is_some_and(|&(failures, next)| failures > RETRIES || now < next)
    }

    /// Forgets the processes that left the plan.
    fn retain(&mut self, plan: &BTreeSet<u32>) {
        self.0.retain(|pid, _| plan.contains(pid));
    }
}

/// What each stream asks for, in order; the Windows mixer converts (`AUTOCONVERTPCM`). The first
/// is what `Opened` reports.
const FORMATS: [(Format, bool); 4] = [
    (format_of(48_000, SampleFormat::F32), true),
    (format_of(48_000, SampleFormat::F32), false),
    (format_of(48_000, SampleFormat::I16), false),
    (format_of(44_100, SampleFormat::I16), false),
];

const fn format_of(rate: u32, sample: SampleFormat) -> Format {
    Format::standard(rate, 2, sample)
}

/// Which processes a capture wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wanted {
    /// Every app but these keys.
    System { exclude: Vec<String> },
    /// One app by key.
    App(String),
}

/// The processes whose trees are captured, one include stream each (research R10, the old app's
/// `plan_captures`). Each session's process is captured through the highest of its chain of
/// same-executable ancestors (up to its [`app_root`]) whose tree holds nothing forbidden:
/// CapturaX's own tree and, for System, the excluded apps' processes (a launcher that started
/// Discord is captured through its children instead). A session whose own tree holds a forbidden
/// process is not captured. A process already in a chosen one's tree is left out, so nothing is
/// captured twice. Processes gone from the table are skipped.
pub(crate) fn plan(wanted: &Wanted, sessions: &[u32], table: &ProcessTable, own: u32) -> BTreeSet<u32> {
    let own_tree = table.tree(own);
    let forbidden = |pid: u32| {
        own_tree.contains(&pid)
            || match wanted {
                Wanted::System { exclude } => table.key(pid).is_some_and(|key| exclude.contains(&key)),
                Wanted::App(_) => false,
            }
    };
    let mut chosen = BTreeSet::new();
    let mut seen = HashSet::new();
    for &pid in sessions {
        if pid == 0 || !seen.insert(pid) || forbidden(pid) {
            continue;
        }
        let Some(key) = table.key(pid) else {
            continue;
        };
        let wanted_key = match wanted {
            Wanted::System { .. } => !key.is_empty(),
            Wanted::App(app) => key == *app,
        };
        if !wanted_key {
            continue;
        }
        // The chain from the process up to its app root, all running the same executable.
        let root = app_root(table, pid);
        let mut chain = vec![pid];
        for ancestor in table.ancestors(pid) {
            if chain.last() == Some(&root) {
                break;
            }
            chain.push(ancestor);
        }
        let pick = chain
            .iter()
            .rev()
            .find(|&&candidate| !table.tree(candidate).into_iter().any(forbidden));
        match pick {
            Some(&pick) => {
                chosen.insert(pick);
            }
            None => log::debug!("audio apps: {key} ({pid}) holds an excluded process; not captured"),
        }
    }
    let nested: Vec<u32> = chosen
        .iter()
        .copied()
        .filter(|&pid| table.ancestors(pid).iter().any(|a| chosen.contains(a)))
        .collect();
    for pid in nested {
        chosen.remove(&pid);
    }
    chosen
}

/// What the capture shares with its threads.
struct Shared {
    samples: Arc<dyn CaptureSamples>,
    on_event: Arc<dyn Fn(CaptureEvent) + Send + Sync>,
    /// The capture is closing: no more `PartRemoved`, every stream ends.
    closing: AtomicBool,
}

/// What wakes the manager.
enum Wake {
    /// A new audio session somewhere.
    Created,
    /// A stream thread ended.
    Ended {
        pid: u32,
        part: u64,
        end: End,
    },
    Stop,
}

/// Why a stream ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// Asked to (out of the plan, or the capture closing).
    Stopped,
    /// Its process exited.
    Exited,
    /// It could not open or stopped with an error.
    Failed,
}

/// The running capture: the manager thread.
pub(crate) struct Loopback {
    shared: Arc<Shared>,
    wake: Sender<Wake>,
}

impl Loopback {
    /// Starts the manager; `Opened` comes first, then the parts. Only `System` and `App` targets.
    pub(crate) fn open(
        target: CaptureTarget,
        samples: Arc<dyn CaptureSamples>,
        on_event: Arc<dyn Fn(CaptureEvent) + Send + Sync>,
    ) -> Result<Self, AudioError> {
        let wanted = match target {
            CaptureTarget::System { exclude } => Wanted::System { exclude },
            CaptureTarget::App(key) => Wanted::App(key),
            CaptureTarget::Input(_) => return Err(AudioError::Unsupported),
        };
        // An activation refused before does not stop this one: it may be taken now.
        if !has_loopback(build()) {
            return Err(AudioError::Unsupported);
        }
        let shared = Arc::new(Shared {
            samples,
            on_event,
            closing: AtomicBool::new(false),
        });
        let (wake, woken) = mpsc::channel();
        let (thread_shared, thread_wake) = (Arc::clone(&shared), wake.clone());
        std::thread::Builder::new()
            .name("audio-apps".into())
            .spawn(move || manage(&wanted, &thread_shared, &woken, &thread_wake))
            .map_err(|error| AudioError::Failed(format!("audio-apps thread: {error}")))?;
        Ok(Self { shared, wake })
    }

    /// Asks every stream to end; `Closed` follows once they did. Returns at once.
    pub(crate) fn close(&self) {
        self.shared.closing.store(true, Ordering::Release);
        let _ = self.wake.send(Wake::Stop);
    }
}

/// A running stream.
struct Part {
    id: u64,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

fn manage(wanted: &Wanted, shared: &Arc<Shared>, woken: &Receiver<Wake>, wake: &Sender<Wake>) {
    {
        let _com = Com::init();
        // SAFETY: COM is initialized on this thread.
        let enumerator: windows::core::Result<IMMDeviceEnumerator> =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
        match enumerator {
            Ok(enumerator) => {
                (shared.on_event)(CaptureEvent::Opened { format: FORMATS[0].0 });
                follow(wanted, shared, woken, wake, &enumerator);
            }
            Err(error) => (shared.on_event)(CaptureEvent::Error(AudioError::Failed(text(&error)))),
        }
    }
    (shared.on_event)(CaptureEvent::Closed);
}

/// Keeps the streams as the plan says until the stop, then ends them and waits for their threads.
fn follow(
    wanted: &Wanted,
    shared: &Arc<Shared>,
    woken: &Receiver<Wake>,
    wake: &Sender<Wake>,
    enumerator: &IMMDeviceEnumerator,
) {
    static NEXT_PART: AtomicU64 = AtomicU64::new(1);
    // SAFETY: no preconditions.
    let own = unsafe { GetCurrentProcessId() };
    let notify = Mutex::new(wake.clone());
    let mut sessions = Sessions::with_wake(move || {
        let _ = notify.lock().map(|sender| sender.send(Wake::Created));
    });
    let mut parts: HashMap<u32, Part> = HashMap::new();
    // Streams asked to stop, until their thread ends.
    let mut stopping: HashMap<u64, JoinHandle<()>> = HashMap::new();
    // Processes whose stream failed, tried again later while they stay in the plan.
    let mut failed = Retries::default();
    let mut table = ProcessTable::default();
    let mut processes: Vec<u32> = Vec::new();
    let mut refresh = true;
    let mut endpoints_read: Option<Instant> = None;
    let mut planned: Option<BTreeSet<u32>> = None;
    loop {
        if endpoints_read.is_none_or(|at| at.elapsed() >= ENDPOINTS_EVERY) {
            sessions.follow_endpoints(enumerator);
            endpoints_read = Some(Instant::now());
        }
        let mut now: Vec<u32> = sessions.read().iter().map(|session| session.pid).collect();
        now.sort_unstable();
        now.dedup();
        // The table is read again when the sessions' processes change or a stream ended (its
        // process may be gone, its children orphaned).
        if refresh || now != processes {
            table = ProcessTable::snapshot();
            processes = now;
            refresh = false;
        }
        let plan = plan(wanted, &processes, &table, own);
        if planned.as_ref() != Some(&plan) {
            log::debug!("audio apps: plan {plan:?}");
            planned = Some(plan.clone());
        }
        failed.retain(&plan);
        let leaving: Vec<u32> = parts.keys().copied().filter(|pid| !plan.contains(pid)).collect();
        for pid in leaving {
            if let Some(part) = parts.remove(&pid) {
                part.stop.store(true, Ordering::Release);
                stopping.insert(part.id, part.thread);
            }
        }
        for &pid in &plan {
            if parts.contains_key(&pid) || failed.waits(pid, Instant::now()) {
                continue;
            }
            let id = NEXT_PART.fetch_add(1, Ordering::Relaxed);
            let stop = Arc::new(AtomicBool::new(false));
            let (thread_shared, thread_stop, ended) = (Arc::clone(shared), Arc::clone(&stop), wake.clone());
            let spawned = std::thread::Builder::new().name("audio-app".into()).spawn(move || {
                let end = stream(pid, id, &thread_shared, &thread_stop);
                let _ = ended.send(Wake::Ended { pid, part: id, end });
            });
            match spawned {
                Ok(thread) => {
                    parts.insert(pid, Part { id, stop, thread });
                }
                Err(error) => {
                    log::warn!("audio apps: audio-app thread: {error}");
                    failed.failed(pid, Instant::now());
                }
            }
        }

        match woken.recv_timeout(TICK) {
            Ok(Wake::Created) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Wake::Ended { pid, part, end }) => {
                if let Some(thread) = stopping.remove(&part) {
                    let _ = thread.join();
                } else if parts.get(&pid).is_some_and(|p| p.id == part)
                    && let Some(ended) = parts.remove(&pid)
                {
                    let _ = ended.thread.join();
                    if end == End::Failed {
                        failed.failed(pid, Instant::now());
                    }
                    refresh = true;
                }
            }
            Ok(Wake::Stop) | Err(RecvTimeoutError::Disconnected) => break,
        }
        if shared.closing.load(Ordering::Acquire) {
            break;
        }
    }
    for part in parts.values() {
        part.stop.store(true, Ordering::Release);
    }
    for (_, part) in parts.drain() {
        let _ = part.thread.join();
    }
    for (_, thread) in stopping.drain() {
        let _ = thread.join();
    }
}

/// A handle on a process that tells when it exited; closed when dropped.
struct Process(HANDLE);

impl Process {
    fn open(pid: u32) -> Option<Self> {
        // SAFETY: no preconditions; a null handle is checked.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        (!handle.is_null()).then_some(Self(handle))
    }

    fn exited(&self) -> bool {
        // SAFETY: the handle lives as long as self.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: opened in `open`, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// One include stream on `pid`'s tree until it is asked to stop, the process exits or the stream
/// fails.
fn stream(pid: u32, part: u64, shared: &Shared, stop: &AtomicBool) -> End {
    let _com = Com::init();
    let _pro_audio = ProAudio::register();
    let stopped = || stop.load(Ordering::Acquire) || shared.closing.load(Ordering::Acquire);
    // Held from before the activation, so an id reused after the exit is not taken for it.
    let Some(process) = Process::open(pid) else {
        log::debug!("audio app {pid}: gone before its stream");
        return End::Exited;
    };
    let opened = match open(pid, &stopped) {
        Ok(Some(opened)) => opened,
        Ok(None) => return End::Stopped,
        Err(error) => {
            log::info!("audio app {pid}: no stream: {error}");
            return End::Failed;
        }
    };
    log::info!("audio app {pid}: part {part} in {}", opened.format);
    let added = !stopped();
    if added {
        (shared.on_event)(CaptureEvent::PartAdded(part));
    }
    let end = opened.run(part, shared, &stopped, &process);
    if end == End::Failed {
        log::info!("audio app {pid}: part {part} failed");
    }
    drop(opened);
    if added && !shared.closing.load(Ordering::Acquire) {
        (shared.on_event)(CaptureEvent::PartRemoved(part));
    }
    end
}

/// A started include stream. Fields drop in order: the service, the client, then its event.
struct Opened {
    capture: IAudioCaptureClient,
    client: IAudioClient,
    event: Event,
    format: Format,
}

/// Activates and starts the include stream; None when asked to stop while waiting.
fn open(pid: u32, stopped: &dyn Fn() -> bool) -> Result<Option<Opened>, AudioError> {
    let failed = |e: windows::core::Error| AudioError::Failed(text(&e));
    let activated = activate(pid, stopped);
    match &activated {
        Ok(Some(_)) => REFUSED.store(false, Ordering::Relaxed),
        Err(AudioError::Unsupported) => REFUSED.store(true, Ordering::Relaxed),
        _ => {}
    }
    let Some(client) = activated? else {
        return Ok(None);
    };
    let event = Event::new()?;
    let mut last = None;
    let mut chosen = None;
    for (format, extensible) in FORMATS {
        let wave = format::wave_format(format, 3);
        let plain = WAVEFORMATEX {
            wFormatTag: if format.sample == SampleFormat::F32 {
                WAVE_FORMAT_IEEE_FLOAT as u16
            } else {
                WAVE_FORMAT_PCM as u16
            },
            cbSize: 0,
            ..wave.Format
        };
        let pointer: *const WAVEFORMATEX = if extensible {
            (&raw const wave).cast()
        } else {
            &raw const plain
        };
        // SAFETY: a COM call on this thread; the format outlives it.
        let initialized = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                SHARED_BUFFER_HNS,
                0,
                pointer,
                None,
            )
        };
        match initialized {
            Ok(()) => {
                chosen = Some(format);
                break;
            }
            Err(error) => last = Some(error),
        }
    }
    let Some(format) = chosen else {
        return Err(last.map_or(AudioError::Format, failed));
    };
    // SAFETY: COM calls on this thread on the client just initialized; the event outlives it.
    unsafe {
        client.SetEventHandle(event.0).map_err(failed)?;
        let capture: IAudioCaptureClient = client.GetService().map_err(failed)?;
        client.Start().map_err(failed)?;
        Ok(Some(Opened {
            capture,
            client,
            event,
            format,
        }))
    }
}

impl Opened {
    fn run(&self, part: u64, shared: &Shared, stopped: &dyn Fn() -> bool, process: &Process) -> End {
        let sample_bytes = format::bytes(self.format.sample);
        let channels = usize::from(self.format.channels);
        let mut samples = Vec::new();
        let mut packets = super::packet::Packets::new(format!("part {part}"));
        loop {
            self.event.wait();
            if stopped() {
                return End::Stopped;
            }
            if process.exited() {
                return End::Exited;
            }
            loop {
                let captured;
                // SAFETY: COM calls on this thread; the packet is read before it is released.
                unsafe {
                    let Ok(available) = self.capture.GetNextPacketSize() else {
                        return End::Failed;
                    };
                    if available == 0 {
                        break;
                    }
                    let (mut data, mut frames, mut flags, mut qpc) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                    if self
                        .capture
                        .GetBuffer(&raw mut data, &raw mut frames, &raw mut flags, None, Some(&raw mut qpc))
                        .is_err()
                    {
                        return End::Failed;
                    }
                    captured = packets.time(flags, qpc, frames, self.format.rate);
                    let count = frames as usize * channels;
                    samples.clear();
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        samples.resize(count, 0.0);
                    } else {
                        let bytes = std::slice::from_raw_parts(data, count * sample_bytes);
                        format::read(self.format.sample, bytes, &mut samples);
                    }
                    if self.capture.ReleaseBuffer(frames).is_err() {
                        return End::Failed;
                    }
                }
                shared.samples.on_samples(part, &samples, self.format, captured);
            }
        }
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: a COM call on this thread; the client is released right after.
        let _ = unsafe { self.client.Stop() };
    }
}

/// The activation's completion: it only wakes the waiting stream thread.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _operation: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

/// The process-loopback audio client of `pid`'s tree; None when asked to stop while waiting.
fn activate(pid: u32, stopped: &dyn Fn() -> bool) -> Result<Option<IAudioClient>, AudioError> {
    let failed = |e: windows::core::Error| activation_error(&e);
    let (done, completed) = mpsc::sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(done).into();
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // The blob points at `params` on this stack: the variant must never be cleared
    // (`PropVariantClear` would free it), hence `ManuallyDrop`.
    let mut variant = ManuallyDrop::new(PROPVARIANT::default());
    // SAFETY: writes the variant's type and blob fields, which the union holds for `VT_BLOB`.
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: (&raw mut params).cast(),
        };
    }
    // SAFETY: the variant and the parameters it points at outlive the activation: the result is
    // waited for below, or the activation's own copy is used (the system copies the blob).
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const *variant),
            &handler,
        )
    }
    .map_err(failed)?;
    let started = Instant::now();
    loop {
        match completed.recv_timeout(Duration::from_millis(100)) {
            Ok(()) => break,
            Err(_) if stopped() => return Ok(None),
            Err(_) if started.elapsed() >= ACTIVATION_LIMIT => {
                return Err(AudioError::Failed("the activation did not complete".into()));
            }
            Err(_) => {}
        }
    }
    let mut result = HRESULT(0);
    let mut interface = None;
    // SAFETY: the operation completed; the out values are owned.
    unsafe { operation.GetActivateResult(&raw mut result, &raw mut interface) }.map_err(failed)?;
    result.ok().map_err(failed)?;
    let interface = interface.ok_or_else(|| failed(E_FAIL.into()))?;
    interface.cast().map(Some).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// explorer (10) started chrome (20), whose renderer (21) started an audio process (22);
    /// discord (30) under explorer; a launcher (50) started Discord (51) and its own audio helper
    /// (52); code (60) started CapturaX (61), which has a child (62); a game (70) under code.
    fn table() -> ProcessTable {
        ProcessTable::from_entries([
            (4, 0, "System".to_owned()),
            (10, 4, "explorer.exe".to_owned()),
            (20, 10, "chrome.exe".to_owned()),
            (21, 20, "chrome.exe".to_owned()),
            (22, 21, "chrome.exe".to_owned()),
            (30, 10, "Discord.exe".to_owned()),
            (50, 10, "launcher.exe".to_owned()),
            (51, 50, "Discord.exe".to_owned()),
            (52, 50, "launcher.exe".to_owned()),
            (60, 10, "Code.exe".to_owned()),
            (61, 60, "capturax.exe".to_owned()),
            (62, 61, "capturax.exe".to_owned()),
            (63, 60, "Code.exe".to_owned()),
            (70, 60, "game.exe".to_owned()),
        ])
    }

    fn system(exclude: &[&str]) -> Wanted {
        Wanted::System {
            exclude: exclude.iter().map(|&key| key.to_owned()).collect(),
        }
    }

    #[test]
    fn process_loopback_is_there_from_windows_10_version_2004_on() {
        assert!(!has_loopback(Some(18_363)), "10 version 1909");
        assert!(has_loopback(Some(19_041)), "10 version 2004");
        assert!(has_loopback(Some(26_100)), "11 version 24H2");
        assert!(has_loopback(None), "not read: an activation tells");
        assert!(build().is_some_and(|build| build > 10_000), "this PC's own");
    }

    #[test]
    fn only_a_refusal_as_not_supported_makes_app_sound_unavailable() {
        let error = |code: HRESULT| activation_error(&code.into());
        assert_eq!(error(E_NOTIMPL), AudioError::Unsupported);
        assert_eq!(error(ERROR_NOT_SUPPORTED.to_hresult()), AudioError::Unsupported);
        assert!(matches!(error(E_FAIL), AudioError::Failed(_)));
    }

    #[test]
    fn an_app_is_captured_through_its_root() {
        let plan = plan(&system(&[]), &[22, 30], &table(), 61);
        assert_eq!(plan, BTreeSet::from([20, 30]));
    }

    #[test]
    fn excluded_apps_are_left_out_and_their_launcher_captured_through_its_children() {
        let table = table();
        assert_eq!(
            plan(&system(&["discord"]), &[22, 30, 51], &table, 61),
            BTreeSet::from([20])
        );
        // The launcher's helper plays: the launcher's tree holds Discord, so only the helper's.
        assert_eq!(plan(&system(&["discord"]), &[52], &table, 61), BTreeSet::from([52]));
        // Without the exclusion the launcher's whole tree is one stream.
        assert_eq!(plan(&system(&[]), &[52, 51], &table, 61), BTreeSet::from([50]));
        // The launcher itself plays: its tree holds Discord and it has no other way in.
        assert_eq!(plan(&system(&["discord"]), &[50], &table, 61), BTreeSet::new());
    }

    #[test]
    fn capturax_and_the_trees_holding_it_are_never_captured() {
        let table = table();
        // CapturaX's own sessions.
        assert_eq!(plan(&system(&[]), &[61, 62], &table, 61), BTreeSet::new());
        // The editor that started CapturaX plays through a child: only the child's tree; the
        // game it started is its own app.
        assert_eq!(plan(&system(&[]), &[63, 70], &table, 61), BTreeSet::from([63, 70]));
        assert_eq!(plan(&system(&[]), &[60], &table, 61), BTreeSet::new());
        // An app capture cannot take CapturaX either.
        assert_eq!(
            plan(&Wanted::App("code".into()), &[60, 63], &table, 61),
            BTreeSet::from([63])
        );
    }

    #[test]
    fn an_app_capture_takes_only_its_key() {
        let table = table();
        let chrome = Wanted::App("chrome".into());
        assert_eq!(plan(&chrome, &[22, 30, 21], &table, 61), BTreeSet::from([20]));
        // An app capture ignores the System exclusions: Discord under the launcher is its own.
        let discord = Wanted::App("discord".into());
        assert_eq!(plan(&discord, &[30, 51, 52], &table, 61), BTreeSet::from([30, 51]));
    }

    #[test]
    fn nested_and_gone_processes_are_captured_once_or_not_at_all() {
        let table = table();
        // A child whose parent of another executable is chosen is in that tree already.
        assert_eq!(plan(&system(&[]), &[50, 52, 51], &table, 61), BTreeSet::from([50]));
        // Repeated, unknown and system-sound (0) ids.
        assert_eq!(plan(&system(&[]), &[30, 30, 99, 0], &table, 61), BTreeSet::from([30]));
    }

    #[test]
    fn a_failed_stream_is_tried_again_every_3_s_five_times() {
        let mut retries = Retries::default();
        let start = Instant::now();
        assert!(!retries.waits(7, start), "never failed: tried");
        let mut at = start;
        for attempt in 1..=RETRIES {
            retries.failed(7, at);
            assert!(retries.waits(7, at + Duration::from_secs(2)), "attempt {attempt}");
            at += RETRY_EVERY;
            assert!(!retries.waits(7, at), "attempt {attempt}: due");
        }
        // The sixth failure (the fifth retry failed): given up.
        retries.failed(7, at);
        assert!(retries.waits(7, at + Duration::from_secs(60)));
        // Out of the plan (the app exited): forgotten.
        retries.retain(&BTreeSet::from([8]));
        assert!(!retries.waits(7, at));
    }
}
