//! The audio session on Windows (research R2, R7), ported from the spike's WASAPI engine.
//!
//! Each side runs on its own thread (`audio-in`, `audio-out`) in the multithreaded COM apartment,
//! registered with MMCSS "Pro Audio", waiting on its WASAPI event with a 100 ms timeout. Every
//! wake checks the session's stop flag and the side's reopen requests, so nothing the app asks
//! waits for a device: close and reopen are seen within 100 ms. Every outcome is an event.
//!
//! - **Shared**: the endpoint's mix format, any rate and channel count. `IAudioClient3` with the
//!   shortest period the Windows mixer allows; else the normal `Initialize` with a 20 ms buffer.
//!   The output keeps 1.5 periods queued in Windows, or its whole buffer on a period of 10 ms or
//!   more, where a device can take two periods at once (FR-003b, research R17).
//! - **Exclusive**: the first format the device takes (samples × rates × channels, research R2),
//!   its minimum period, one period per event. In use or no format → the side opens shared
//!   and reports `SharedAfterInUse`. The output is written only when the device asks; 2 s without
//!   that is a `Reset` (reliability FR-017).
//!
//! The output, shared or exclusive, reopens itself at the first quiet moment once it has played
//! 5 minutes (FR-003a, research R16: a delay grows after it).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::Duration;

use ::audio::layout::Layout;
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, S_OK, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, AUDCLNT_E_CPUUSAGE_EXCEEDED,
    AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_ENDPOINT_CREATE_FAILED,
    AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED, AUDCLNT_E_RESOURCES_INVALIDATED, AUDCLNT_E_SERVICE_NOT_RUNNING,
    AUDCLNT_E_UNSUPPORTED_FORMAT, AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, DEVICE_STATE, DEVICE_STATE_ACTIVE, IAudioCaptureClient, IAudioClient,
    IAudioClient3, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole,
    eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, WaitForSingleObject,
};
use windows::core::{HRESULT, HSTRING, Interface, w};

use super::{Com, format};
use crate::audio::{AudioError, Format, OnSessionEvent, Samples, SessionEvent, SessionRequest, Side, StreamMode};

/// How long a side waits for its device before checking the stop flag and its requests.
const WAIT_MS: u32 = 100;
/// The waits in a row without a request from the device that make an exclusive output stalled:
/// 2 s. Waits and not a clock, so the PC's own sleep is not taken for a stall.
const STALLED_WAITS: u32 = 2_000 / WAIT_MS;
/// The WASAPI buffer of a shared side opened the normal way: 20 ms.
pub(super) const SHARED_BUFFER_HNS: i64 = 200_000;
/// The rates exclusive mode tries after the other side's.
const EXCLUSIVE_RATES: [u32; 3] = [48_000, 44_100, 96_000];
/// `HRESULT_FROM_WIN32(ERROR_NOT_FOUND)`: no endpoint with that id.
const NOT_FOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);

/// What a side opens.
struct Open {
    /// The endpoint id; None is the default output.
    device: Option<String>,
    exclusive: bool,
}

/// What both sides share.
struct Shared {
    number: u64,
    samples: Arc<dyn Samples>,
    on_event: OnSessionEvent,
    stop: AtomicBool,
    /// Sides whose thread has not ended; the last one posts `Closed`.
    running: AtomicUsize,
    /// The rate each side runs at (0: not open), for the other side's exclusive probe.
    rates: [AtomicU32; 2],
}

impl Shared {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn error(&self, side: Side, error: AudioError) {
        log::warn!("audio {side:?}: {error}");
        (self.on_event)(SessionEvent::Error {
            number: self.number,
            side,
            error,
        });
    }

    /// A side's thread ended; the last one reports the session closed.
    fn finished(&self) {
        if self.running.fetch_sub(1, Ordering::AcqRel) == 1 {
            (self.on_event)(SessionEvent::Closed { number: self.number });
        }
    }

    fn rate(&self, side: Side) -> &AtomicU32 {
        &self.rates[match side {
            Side::Input => 0,
            Side::Output => 1,
        }]
    }
}

pub(crate) struct Session {
    shared: Arc<Shared>,
    /// None for an output-only session.
    input: Option<Sender<Open>>,
    /// None for an input-only session (a capture, recording research R12).
    output: Option<Sender<Open>>,
}

impl Session {
    pub(crate) fn open(request: SessionRequest, samples: Arc<dyn Samples>, on_event: OnSessionEvent) -> Self {
        let input = request.input.map(|input| Open {
            device: Some(input),
            exclusive: request.input_exclusive,
        });
        let output = Open {
            device: request.output,
            exclusive: request.output_exclusive,
        };
        Self::start(request.number, input, Some(output), samples, on_event)
    }

    /// An input alone, shared (recording research R12): only the `audio-in` thread runs.
    pub(crate) fn open_input(number: u64, input: String, samples: Arc<dyn Samples>, on_event: OnSessionEvent) -> Self {
        let input = Open {
            device: Some(input),
            exclusive: false,
        };
        Self::start(number, Some(input), None, samples, on_event)
    }

    fn start(
        number: u64,
        input: Option<Open>,
        output: Option<Open>,
        samples: Arc<dyn Samples>,
        on_event: OnSessionEvent,
    ) -> Self {
        let shared = Arc::new(Shared {
            number,
            samples,
            on_event,
            stop: AtomicBool::new(false),
            running: AtomicUsize::new(usize::from(input.is_some()) + usize::from(output.is_some())),
            rates: [AtomicU32::new(0), AtomicU32::new(0)],
        });
        let input = input.map(|open| spawn(Side::Input, open, &shared));
        let output = output.map(|open| spawn(Side::Output, open, &shared));
        Self { shared, input, output }
    }

    /// Ignored by an output-only session.
    pub(crate) fn reopen_input(&self, input: String, exclusive: bool) {
        if let Some(sender) = &self.input {
            let _ = sender.send(Open {
                device: Some(input),
                exclusive,
            });
        }
    }

    /// Ignored by an input-only session.
    pub(crate) fn reopen_output(&self, output: Option<String>, exclusive: bool) {
        if let Some(sender) = &self.output {
            let _ = sender.send(Open {
                device: output,
                exclusive,
            });
        }
    }

    pub(crate) fn close(&self) {
        self.shared.stop.store(true, Ordering::Release);
    }
}

/// Starts a side's thread; when it cannot start, the side's error is posted from here.
fn spawn(side: Side, first: Open, shared: &Arc<Shared>) -> Sender<Open> {
    let (sender, requests) = mpsc::channel();
    let name = match side {
        Side::Input => "audio-in",
        Side::Output => "audio-out",
    };
    let thread_shared = Arc::clone(shared);
    let started = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || run(side, first, &requests, &thread_shared));
    if let Err(error) = started {
        shared.error(side, AudioError::Failed(format!("{name} thread: {error}")));
        shared.finished();
    }
    sender
}

/// What ends a running stream.
enum Next {
    Reopen(Open),
    Stop,
    Failed(AudioError),
}

fn run(side: Side, first: Open, requests: &Receiver<Open>, shared: &Shared) {
    {
        let _com = Com::init();
        let _pro_audio = ProAudio::register();
        let mut next = Some(first);
        // The endpoint whose stream was cut off, until a stream opens again.
        let mut cut: Option<Option<String>> = None;
        while let Some(open) = next.take() {
            if shared.stopped() {
                break;
            }
            let again = cut.as_ref() == Some(&open.device);
            next = match Stream::open(side, &open, shared, again) {
                Ok(stream) => {
                    cut = None;
                    shared.rate(side).store(stream.format.rate, Ordering::Release);
                    stream.report(shared);
                    let end = stream.run(requests, shared);
                    drop(stream);
                    shared.rate(side).store(0, Ordering::Release);
                    match end {
                        Next::Reopen(open) => Some(open),
                        Next::Stop => None,
                        Next::Failed(error) => {
                            if error == AudioError::Reset {
                                cut = Some(open.device);
                            }
                            shared.error(side, error);
                            idle(requests, shared)
                        }
                    }
                }
                Err(error) => {
                    shared.error(side, error);
                    idle(requests, shared)
                }
            };
        }
    }
    shared.finished();
}

/// A side without a stream (after an error) waits for a reopen or the stop.
fn idle(requests: &Receiver<Open>, shared: &Shared) -> Option<Open> {
    loop {
        if shared.stopped() {
            return None;
        }
        match requests.recv_timeout(Duration::from_millis(WAIT_MS.into())) {
            Ok(open) => return Some(latest(open, requests)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

/// The last of the waiting requests: only the newest one is opened.
fn latest(mut open: Open, requests: &Receiver<Open>) -> Open {
    while let Ok(newer) = requests.try_recv() {
        open = newer;
    }
    open
}

/// What a running stream checks at each wake.
fn control(requests: &Receiver<Open>, shared: &Shared) -> Option<Next> {
    if shared.stopped() {
        return Some(Next::Stop);
    }
    match requests.try_recv() {
        Ok(open) => Some(Next::Reopen(latest(open, requests))),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Next::Stop),
    }
}

/// The platform error of a WASAPI failure (research R7). `exclusive`: during an exclusive open,
/// where an unsupported format makes the side open shared instead. An invalidated device is
/// `Gone` here; [`refused`] and [`interrupted`] tell it from a device that is still there.
fn error(side: Side, exclusive: bool, error: &windows::core::Error) -> AudioError {
    let code = error.code();
    if code == AUDCLNT_E_DEVICE_INVALIDATED || code == NOT_FOUND {
        AudioError::Gone
    } else if code == AUDCLNT_E_DEVICE_IN_USE || code == AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED {
        AudioError::InUse
    } else if exclusive && code == AUDCLNT_E_UNSUPPORTED_FORMAT {
        AudioError::Format
    } else if side == Side::Input && code == E_ACCESSDENIED {
        AudioError::Blocked
    } else {
        AudioError::Failed(text(error))
    }
}

/// The system's text of an error; WASAPI's own codes have none, so they are named.
pub(super) fn text(error: &windows::core::Error) -> String {
    let code = error.code();
    let names = [
        (AUDCLNT_E_DEVICE_INVALIDATED, "AUDCLNT_E_DEVICE_INVALIDATED"),
        (AUDCLNT_E_DEVICE_IN_USE, "AUDCLNT_E_DEVICE_IN_USE"),
        (
            AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED,
            "AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED",
        ),
        (AUDCLNT_E_UNSUPPORTED_FORMAT, "AUDCLNT_E_UNSUPPORTED_FORMAT"),
        (AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, "AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED"),
        (AUDCLNT_E_SERVICE_NOT_RUNNING, "AUDCLNT_E_SERVICE_NOT_RUNNING"),
        (AUDCLNT_E_ENDPOINT_CREATE_FAILED, "AUDCLNT_E_ENDPOINT_CREATE_FAILED"),
        (AUDCLNT_E_CPUUSAGE_EXCEEDED, "AUDCLNT_E_CPUUSAGE_EXCEEDED"),
        (AUDCLNT_E_RESOURCES_INVALIDATED, "AUDCLNT_E_RESOURCES_INVALIDATED"),
    ];
    let message = error.message();
    match names.iter().find(|(c, _)| *c == code) {
        Some((_, name)) => format!("{name} ({:#010X})", code.0),
        None if message.is_empty() => format!("{:#010X}", code.0),
        None => format!("{message} ({:#010X})", code.0),
    }
}

/// The thread's MMCSS registration, reverted when dropped.
pub(super) struct ProAudio(Option<HANDLE>);

impl ProAudio {
    pub(super) fn register() -> Self {
        let mut task = 0u32;
        // SAFETY: a constant task name and a local index.
        match unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &raw mut task) } {
            Ok(handle) => Self(Some(handle)),
            Err(error) => {
                log::warn!("audio: MMCSS Pro Audio: {error}");
                Self(None)
            }
        }
    }
}

impl Drop for ProAudio {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: the handle registered on this thread.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

/// The auto-reset event WASAPI signals when a period is ready.
pub(super) struct Event(pub(super) HANDLE);

impl Event {
    pub(super) fn new() -> Result<Self, AudioError> {
        // SAFETY: an unnamed auto-reset event, closed on drop.
        unsafe { CreateEventW(None, false, false, None) }
            .map(Self)
            .map_err(|e| AudioError::Failed(e.to_string()))
    }

    /// Whether the device signalled within `WAIT_MS`.
    pub(super) fn wait(&self) -> bool {
        // SAFETY: the handle lives as long as self.
        unsafe { WaitForSingleObject(self.0, WAIT_MS) == WAIT_OBJECT_0 }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle created in `new`, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The endpoint's mix format, freed when dropped.
struct Mix(*mut WAVEFORMATEX);

impl Mix {
    fn of(client: &IAudioClient) -> windows::core::Result<Self> {
        // SAFETY: a COM call on this thread; the pointer is WASAPI's allocation, owned here.
        unsafe { client.GetMixFormat() }.map(Self)
    }

    fn format(&self) -> Option<Format> {
        // SAFETY: WASAPI's whole format.
        unsafe { format::format_of(self.0) }
    }

    fn channels_and_mask(&self) -> (u16, u32) {
        // SAFETY: WASAPI's whole format; read unaligned (packed struct).
        unsafe { (self.0.read_unaligned().nChannels, format::mask_of(self.0)) }
    }
}

impl Drop for Mix {
    fn drop(&mut self) {
        // SAFETY: allocated by GetMixFormat with CoTaskMemAlloc, freed once.
        unsafe { CoTaskMemFree(Some(self.0 as _)) };
    }
}

/// The endpoint with this id, active; None is the default output.
fn device(side: Side, id: Option<&str>) -> Result<IMMDevice, AudioError> {
    let failed = |e: windows::core::Error| error(side, false, &e);
    // SAFETY: COM calls on this side's thread, COM initialized; `id` outlives the call.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(failed)?;
        match id {
            None => enumerator.GetDefaultAudioEndpoint(eRender, eConsole).map_err(|e| {
                if e.code() == NOT_FOUND {
                    AudioError::Failed("no default output".into())
                } else {
                    failed(e)
                }
            }),
            Some(id) => {
                let device = enumerator.GetDevice(&HSTRING::from(id)).map_err(failed)?;
                if device.GetState().map_err(failed)? == DEVICE_STATE_ACTIVE {
                    Ok(device)
                } else {
                    Err(AudioError::Gone)
                }
            }
        }
    }
}

/// An initialized audio client, before its service and start.
struct Opened {
    client: IAudioClient,
    format: Format,
    /// The WASAPI buffer and the period, in frames.
    buffer: u32,
    period: u32,
}

fn hns_frames(hns: i64, rate: u32) -> u32 {
    (hns as f64 * f64::from(rate) / 10_000_000.0).round() as u32
}

/// Shared: the mix format, the shortest period through `IAudioClient3`, else a 20 ms buffer.
fn open_shared(side: Side, device: &IMMDevice, event: &Event) -> Result<Opened, AudioError> {
    let failed = |e: windows::core::Error| error(side, false, &e);
    // SAFETY: COM calls on this side's thread; the mix format outlives every call that reads it;
    // the event outlives the client (the stream drops it last).
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(failed)?;
        let mix = Mix::of(&client).map_err(failed)?;
        let format = mix.format().ok_or(AudioError::Format)?;

        if let Ok(client3) = client.cast::<IAudioClient3>() {
            let (mut default, mut fundamental, mut min, mut max) = (0, 0, 0, 0);
            let short = client3
                .GetSharedModeEnginePeriod(
                    mix.0,
                    &raw mut default,
                    &raw mut fundamental,
                    &raw mut min,
                    &raw mut max,
                )
                .and_then(|()| {
                    client3.InitializeSharedAudioStream(AUDCLNT_STREAMFLAGS_EVENTCALLBACK, min, mix.0, None)
                });
            match short {
                Ok(()) => {
                    client.SetEventHandle(event.0).map_err(failed)?;
                    let buffer = client.GetBufferSize().map_err(failed)?;
                    return Ok(Opened {
                        client,
                        format,
                        buffer,
                        period: min,
                    });
                }
                Err(e) => log::info!("audio {side:?}: short shared period refused ({e}); 20 ms buffer"),
            }
        }

        // A client that failed to initialize cannot be initialized again: a new one.
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(failed)?;
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                SHARED_BUFFER_HNS,
                0,
                mix.0,
                None,
            )
            .map_err(failed)?;
        client.SetEventHandle(event.0).map_err(failed)?;
        let mut default = 0i64;
        client.GetDevicePeriod(Some(&raw mut default), None).map_err(failed)?;
        let buffer = client.GetBufferSize().map_err(failed)?;
        Ok(Opened {
            client,
            format,
            buffer,
            period: hns_frames(default, format.rate),
        })
    }
}

/// Exclusive: the first format the device takes, its minimum period, one period per buffer.
fn open_exclusive(
    side: Side,
    device: &IMMDevice,
    event: &Event,
    other_rate: Option<u32>,
) -> Result<Opened, AudioError> {
    let failed = |e: windows::core::Error| error(side, true, &e);
    // SAFETY: COM calls on this side's thread; each wave format outlives the calls that read it;
    // the event outlives the client.
    unsafe {
        let probe: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(failed)?;
        let (mix_channels, mix_mask) = Mix::of(&probe).map_err(failed)?.channels_and_mask();
        let mut rates = Vec::new();
        for rate in other_rate.into_iter().chain(EXCLUSIVE_RATES) {
            if !rates.contains(&rate) {
                rates.push(rate);
            }
        }
        let mut channels = vec![2];
        if mix_channels != 2 {
            channels.push(mix_channels);
        }

        let mut found = None;
        'search: for sample in format::EXCLUSIVE_SAMPLES {
            for &rate in &rates {
                for &count in &channels {
                    let mask = if count == mix_channels {
                        mix_mask
                    } else {
                        format::standard_mask(count)
                    };
                    let format = Format {
                        rate,
                        channels: count,
                        layout: Layout::from_mask(count, mask),
                        sample,
                    };
                    let wave = format::wave_format(format, mask);
                    let result = probe.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, (&raw const wave).cast(), None);
                    if result == S_OK {
                        found = Some((format, wave));
                        break 'search;
                    }
                    // In use, not allowed or gone: no other format will do. Anything else is
                    // this format refused (drivers differ in the code they give).
                    if [
                        AUDCLNT_E_DEVICE_IN_USE,
                        AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED,
                        AUDCLNT_E_DEVICE_INVALIDATED,
                    ]
                    .contains(&result)
                    {
                        return Err(failed(result.into()));
                    }
                }
            }
        }
        let (format, wave) = found.ok_or(AudioError::Format)?;

        let mut minimum = 0i64;
        probe.GetDevicePeriod(None, Some(&raw mut minimum)).map_err(failed)?;
        let mut period = minimum;
        // In exclusive event mode the buffer is one period; a period the device cannot align is
        // retried with the size it proposes (the spike's rule).
        for _ in 0..2 {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(failed)?;
            let initialized = client.Initialize(
                AUDCLNT_SHAREMODE_EXCLUSIVE,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                period,
                period,
                (&raw const wave).cast(),
                None,
            );
            match initialized {
                Ok(()) => {
                    client.SetEventHandle(event.0).map_err(failed)?;
                    let buffer = client.GetBufferSize().map_err(failed)?;
                    return Ok(Opened {
                        client,
                        format,
                        buffer,
                        period: buffer,
                    });
                }
                Err(e) if e.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
                    let frames = client.GetBufferSize().map_err(failed)?;
                    period = (10_000_000.0 * f64::from(frames) / f64::from(format.rate)).round() as i64;
                }
                Err(e) => return Err(failed(e)),
            }
        }
        Err(AudioError::Failed("the device refused every exclusive period".into()))
    }
}

/// What an exclusive output does after a wait.
#[derive(Debug, PartialEq, Eq)]
enum Turn {
    Write,
    /// The device did not ask: writing now would overwrite sound it has not played.
    Skip,
    Stalled,
}

/// The waits in a row in which the device did not ask for sound (reliability FR-017).
#[derive(Default)]
struct Stall {
    missed: u32,
}

impl Stall {
    fn turn(&mut self, asked: bool) -> Turn {
        if asked {
            self.missed = 0;
            return Turn::Write;
        }
        self.missed += 1;
        if self.missed < STALLED_WAITS {
            Turn::Skip
        } else {
            Turn::Stalled
        }
    }
}

/// The side's WASAPI service.
enum Io {
    Capture(IAudioCaptureClient),
    Render(IAudioRenderClient),
}

/// The endpoint's state now; None when the system does not say.
fn state(device: &IMMDevice) -> Option<DEVICE_STATE> {
    // SAFETY: a COM call on this side's thread.
    unsafe { device.GetState() }.ok()
}

/// The error of an open: `Gone` from an endpoint that is still active is `InUse`, as another app
/// holds the device in exclusive mode. `again`: the endpoint's stream was cut off and has not
/// opened since; there it is a `Reset`, the device not usable yet (reliability research R3).
fn refused(error: AudioError, state: Option<DEVICE_STATE>, again: bool) -> AudioError {
    if error == AudioError::Gone && state == Some(DEVICE_STATE_ACTIVE) {
        if again { AudioError::Reset } else { AudioError::InUse }
    } else {
        error
    }
}

/// The error of a stream that was running (reliability research R3): an invalidated device, a
/// stopped service or invalidated resources are a `Reset`, unless the endpoint is known to have
/// left. Another app taking the device in exclusive mode looks the same here (measured: the
/// shared streams on it are invalidated, the endpoint stays); the next open tells it.
fn interrupted(side: Side, e: &windows::core::Error, state: Option<DEVICE_STATE>) -> AudioError {
    let error = error(side, false, e);
    let cut = error == AudioError::Gone
        || [AUDCLNT_E_SERVICE_NOT_RUNNING, AUDCLNT_E_RESOURCES_INVALIDATED].contains(&e.code());
    if cut { cut_off(state) } else { error }
}

/// The error of a stream that was cut off or stalled: a `Reset`, unless the endpoint is known to
/// have left.
fn cut_off(state: Option<DEVICE_STATE>) -> AudioError {
    match state {
        Some(state) if state != DEVICE_STATE_ACTIVE => AudioError::Gone,
        _ => AudioError::Reset,
    }
}

/// What `exclusive` starts, else what `shared` does: drivers refuse exclusive mode with many codes, so any will do,
/// as in GStreamer's `wasapi2`. Not for a device that left: it is opened again as it was (reliability research R3).
fn exclusive_or_shared<T>(
    side: Side,
    exclusive: impl FnOnce() -> Result<T, AudioError>,
    shared: impl FnOnce() -> Result<T, AudioError>,
) -> Result<T, AudioError> {
    match exclusive() {
        Err(refused) if refused != AudioError::Gone => {
            log::info!("audio {side:?}: exclusive refused ({refused}); shared");
            shared()
        }
        started => started,
    }
}

/// A started side. Fields drop in order: the service, the client, then the event it signals.
struct Stream {
    /// What it opened, for its own reopen (FR-003a).
    endpoint: Option<String>,
    exclusive: bool,
    io: Io,
    client: IAudioClient,
    event: Event,
    device: IMMDevice,
    side: Side,
    mode: StreamMode,
    format: Format,
    buffer: u32,
    period: u32,
}

impl Stream {
    fn open(side: Side, open: &Open, shared: &Shared, again: bool) -> Result<Self, AudioError> {
        let device = device(side, open.device.as_deref())?;
        Self::start(side, open, shared, device.clone()).map_err(|e| refused(e, state(&device), again))
    }

    fn start(side: Side, open: &Open, shared: &Shared, device: IMMDevice) -> Result<Self, AudioError> {
        let start = |mode| Self::start_as(mode, side, open, shared, device.clone());
        if open.exclusive {
            exclusive_or_shared(
                side,
                || start(StreamMode::Exclusive),
                || start(StreamMode::SharedAfterInUse),
            )
        } else {
            start(StreamMode::Shared)
        }
    }

    /// Opened and running in `mode`; whatever fails, the device is let go of.
    fn start_as(
        mode: StreamMode,
        side: Side,
        open: &Open,
        shared: &Shared,
        device: IMMDevice,
    ) -> Result<Self, AudioError> {
        let event = Event::new()?;
        let exclusive = mode == StreamMode::Exclusive;
        let opened = if exclusive {
            let other = shared.rate(match side {
                Side::Input => Side::Output,
                Side::Output => Side::Input,
            });
            let other_rate = Some(other.load(Ordering::Acquire)).filter(|&r| r != 0);
            open_exclusive(side, &device, &event, other_rate)?
        } else {
            open_shared(side, &device, &event)?
        };
        let failed = |e: windows::core::Error| error(side, exclusive, &e);
        // SAFETY: COM calls on this side's thread on the client just initialized.
        let io = unsafe {
            match side {
                Side::Input => Io::Capture(opened.client.GetService().map_err(failed)?),
                Side::Output => Io::Render(opened.client.GetService().map_err(failed)?),
            }
        };
        if exclusive && let Io::Render(render) = &io {
            // The first period, silent: the device's first request comes after it (Microsoft's
            // exclusive sample fills it before the start too).
            // SAFETY: as above; the whole buffer is taken and released, and none of it is written.
            unsafe {
                render.GetBuffer(opened.buffer).map_err(failed)?;
                render
                    .ReleaseBuffer(opened.buffer, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
                    .map_err(failed)?;
            }
        }
        // SAFETY: as above.
        unsafe { opened.client.Start() }.map_err(failed)?;
        Ok(Self {
            endpoint: open.device.clone(),
            exclusive: open.exclusive,
            io,
            client: opened.client,
            event,
            device,
            side,
            mode,
            format: opened.format,
            buffer: opened.buffer,
            period: opened.period,
        })
    }

    fn report(&self, shared: &Shared) {
        // SAFETY: a COM call on this side's thread. A shared stream through `IAudioClient3`
        // reports 0 (measured): it does not say.
        let latency = unsafe { self.client.GetStreamLatency() }.ok().filter(|&hns| hns > 0);
        let event = SessionEvent::Opened {
            number: shared.number,
            side: self.side,
            mode: self.mode,
            format: self.format,
            period_ms: f64::from(self.period) * 1000.0 / f64::from(self.format.rate),
            reported_latency_ms: latency.map(|hns| hns as f64 / 10_000.0),
        };
        log::info!("audio {:?}: {event:?}", self.side);
        (shared.on_event)(event);
    }

    fn failed(&self, e: &windows::core::Error) -> Next {
        // The code itself goes to the log: `Reset` and `Gone` do not carry it.
        log::info!("audio {:?}: the stream stopped: {}", self.side, text(e));
        Next::Failed(interrupted(self.side, e, state(&self.device)))
    }

    /// Moves samples until a reopen, the stop or an error.
    fn run(&self, requests: &Receiver<Open>, shared: &Shared) -> Next {
        match &self.io {
            Io::Capture(capture) => self.capture(capture, requests, shared),
            Io::Render(render) => self.render(render, requests, shared),
        }
    }

    fn capture(&self, capture: &IAudioCaptureClient, requests: &Receiver<Open>, shared: &Shared) -> Next {
        let sample_bytes = format::bytes(self.format.sample);
        let channels = usize::from(self.format.channels);
        let mut samples = Vec::new();
        let mut packets = super::packet::Packets::new("input");
        loop {
            self.event.wait();
            if let Some(next) = control(requests, shared) {
                return next;
            }
            loop {
                let captured;
                // SAFETY: COM calls on this side's thread; the packet is read before it is
                // released.
                unsafe {
                    let available = match capture.GetNextPacketSize() {
                        Ok(frames) => frames,
                        Err(e) => return self.failed(&e),
                    };
                    if available == 0 {
                        break;
                    }
                    let (mut data, mut frames, mut flags, mut qpc) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                    if let Err(e) =
                        capture.GetBuffer(&raw mut data, &raw mut frames, &raw mut flags, None, Some(&raw mut qpc))
                    {
                        return self.failed(&e);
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
                    if let Err(e) = capture.ReleaseBuffer(frames) {
                        return self.failed(&e);
                    }
                }
                shared.samples.on_input(&samples, self.format, captured);
            }
        }
    }

    fn render(&self, render: &IAudioRenderClient, requests: &Receiver<Open>, shared: &Shared) -> Next {
        let exclusive = self.mode == StreamMode::Exclusive;
        let sample_bytes = format::bytes(self.format.sample);
        let channels = usize::from(self.format.channels);
        // Exclusive: every event wants one whole period. Shared: 1.5 periods queued in Windows,
        // the whole buffer on a 10 ms period or longer (a device may take two periods at once).
        let target = if exclusive || self.period >= self.format.rate / 100 {
            self.buffer
        } else {
            (self.period * 3 / 2).min(self.buffer)
        };
        let mut samples = Vec::new();
        // The output reopens itself at a quiet moment every 5 minutes or more (FR-003a).
        let mut resync = audio::resync::Resync::new(self.format.rate);
        let mut stall = Stall::default();
        loop {
            let asked = self.event.wait();
            if let Some(next) = control(requests, shared) {
                return next;
            }
            let turn = if exclusive { stall.turn(asked) } else { Turn::Write };
            let padding = if exclusive && turn == Turn::Write {
                0
            } else {
                // Also on an exclusive output that did not ask: a lost device is told here at once.
                // SAFETY: a COM call on this side's thread.
                match unsafe { self.client.GetCurrentPadding() } {
                    Ok(frames) => frames,
                    Err(e) => return self.failed(&e),
                }
            };
            match turn {
                Turn::Write => {}
                Turn::Skip => continue,
                Turn::Stalled => {
                    log::info!("audio Output: the device asked for no sound for 2 s");
                    return Next::Failed(cut_off(state(&self.device)));
                }
            }
            let frames = target.saturating_sub(padding);
            if frames == 0 {
                continue;
            }
            let count = frames as usize * channels;
            samples.clear();
            samples.resize(count, 0.0);
            shared.samples.fill(&mut samples, self.format);
            // SAFETY: COM calls on this side's thread; WASAPI's buffer holds `frames` frames of
            // the opened format until it is released.
            unsafe {
                let data = match render.GetBuffer(frames) {
                    Ok(data) => data,
                    Err(e) => return self.failed(&e),
                };
                format::write(
                    self.format.sample,
                    &samples,
                    std::slice::from_raw_parts_mut(data, count * sample_bytes),
                );
                if let Err(e) = render.ReleaseBuffer(frames, 0) {
                    return self.failed(&e);
                }
            }
            if resync.feed(&samples, channels) {
                log::info!("audio Output: resync (quiet after 5 minutes)");
                return Next::Reopen(Open {
                    device: self.endpoint.clone(),
                    exclusive: self.exclusive,
                });
            }
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: a COM call on this side's thread; the client is released right after.
        let _ = unsafe { self.client.Stop() };
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Media::Audio::AUDCLNT_E_INVALID_DEVICE_PERIOD;
    use windows::Win32::Media::Audio::{DEVICE_STATE_DISABLED, DEVICE_STATE_NOTPRESENT, DEVICE_STATE_UNPLUGGED};

    use super::*;

    /// What cuts off a running stream.
    const CUTS: [HRESULT; 3] = [
        AUDCLNT_E_DEVICE_INVALIDATED,
        AUDCLNT_E_SERVICE_NOT_RUNNING,
        AUDCLNT_E_RESOURCES_INVALIDATED,
    ];
    const LEFT: [DEVICE_STATE; 3] = [DEVICE_STATE_DISABLED, DEVICE_STATE_NOTPRESENT, DEVICE_STATE_UNPLUGGED];

    #[test]
    fn exclusive_mode_refused_for_any_reason_plays_shared() {
        const INVALID_ARGUMENT: HRESULT = HRESULT(0x8007_0057_u32 as i32);
        let e = |code| error(Side::Output, true, &windows::core::Error::from(code));
        let refusals = [
            e(AUDCLNT_E_INVALID_DEVICE_PERIOD),
            e(AUDCLNT_E_ENDPOINT_CREATE_FAILED),
            e(INVALID_ARGUMENT),
            AudioError::InUse,
            AudioError::Format,
            AudioError::Blocked,
        ];
        for refused in refusals {
            let started = exclusive_or_shared(Side::Output, || Err(refused.clone()), || Ok("shared"));
            assert_eq!(started, Ok("shared"), "{refused:?}");
            // Shared refused too: its own error is the one told.
            let failed = || Err(AudioError::Failed("shared".into()));
            let started = exclusive_or_shared::<()>(Side::Output, || Err(refused), failed);
            assert_eq!(started, Err(AudioError::Failed("shared".into())));
        }
        fn unasked<T>() -> Result<T, AudioError> {
            panic!("shared was asked")
        }
        assert_eq!(
            exclusive_or_shared(Side::Output, || Ok("exclusive"), unasked),
            Ok("exclusive")
        );
        let gone = e(AUDCLNT_E_DEVICE_INVALIDATED);
        assert_eq!(
            exclusive_or_shared::<()>(Side::Output, || Err(gone), unasked),
            Err(AudioError::Gone)
        );
    }

    #[test]
    fn a_running_stream_cut_off_is_reset_while_its_device_stays() {
        for side in [Side::Input, Side::Output] {
            for code in CUTS {
                let e = windows::core::Error::from(code);
                // A state the system cannot say (its service is down) is not a device that left.
                for state in [Some(DEVICE_STATE_ACTIVE), None] {
                    assert_eq!(interrupted(side, &e, state), AudioError::Reset, "{code:?} {state:?}");
                }
                for state in LEFT {
                    assert_eq!(
                        interrupted(side, &e, Some(state)),
                        AudioError::Gone,
                        "{code:?} {state:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_exclusive_output_is_written_only_when_asked() {
        let mut stall = Stall::default();
        // A stall one wait short of 2 s goes on by itself, and the next one counts from zero.
        for _ in 0..3 {
            assert_eq!(stall.turn(true), Turn::Write);
            for _ in 1..STALLED_WAITS {
                assert_eq!(stall.turn(false), Turn::Skip);
            }
        }
        assert_eq!(stall.turn(false), Turn::Stalled);
    }

    #[test]
    fn a_stall_lasts_2_s() {
        assert_eq!(STALLED_WAITS * WAIT_MS, 2_000);
    }

    #[test]
    fn a_stalled_stream_is_reset_while_its_device_stays() {
        for state in [Some(DEVICE_STATE_ACTIVE), None] {
            assert_eq!(cut_off(state), AudioError::Reset, "{state:?}");
        }
        for state in LEFT {
            assert_eq!(cut_off(Some(state)), AudioError::Gone, "{state:?}");
        }
    }

    #[test]
    fn an_event_says_whether_it_was_signalled() {
        let event = Event::new().unwrap();
        assert!(!event.wait());
        // SAFETY: the event lives until the end of the test.
        unsafe { windows::Win32::System::Threading::SetEvent(event.0) }.unwrap();
        assert!(event.wait());
        assert!(!event.wait(), "one signal is one request");
    }

    #[test]
    fn a_running_stream_keeps_its_other_errors() {
        let active = Some(DEVICE_STATE_ACTIVE);
        let e = |code: HRESULT| windows::core::Error::from(code);
        assert_eq!(
            interrupted(Side::Output, &e(AUDCLNT_E_DEVICE_IN_USE), active),
            AudioError::InUse
        );
        assert_eq!(
            interrupted(Side::Input, &e(E_ACCESSDENIED), active),
            AudioError::Blocked
        );
        for state in [active, Some(DEVICE_STATE_UNPLUGGED), None] {
            assert!(matches!(
                interrupted(Side::Output, &e(AUDCLNT_E_CPUUSAGE_EXCEEDED), state),
                AudioError::Failed(_)
            ));
        }
    }

    #[test]
    fn a_first_open_is_never_reset() {
        for side in [Side::Input, Side::Output] {
            for exclusive in [false, true] {
                for state in LEFT.map(Some).into_iter().chain([Some(DEVICE_STATE_ACTIVE), None]) {
                    let open = |code| refused(error(side, exclusive, &windows::core::Error::from(code)), state, false);
                    for code in CUTS {
                        assert_ne!(open(code), AudioError::Reset, "{code:?} {state:?}");
                    }
                    let expected = if state == Some(DEVICE_STATE_ACTIVE) {
                        AudioError::InUse
                    } else {
                        AudioError::Gone
                    };
                    assert_eq!(open(AUDCLNT_E_DEVICE_INVALIDATED), expected, "{state:?}");
                    assert_eq!(open(AUDCLNT_E_DEVICE_IN_USE), AudioError::InUse, "{state:?}");
                }
            }
        }
    }

    #[test]
    fn a_reopen_after_a_cut_tells_not_ready_from_in_use() {
        let reopen = |code: HRESULT, state| {
            refused(
                error(Side::Output, false, &windows::core::Error::from(code)),
                state,
                true,
            )
        };
        let active = Some(DEVICE_STATE_ACTIVE);
        assert_eq!(reopen(AUDCLNT_E_DEVICE_INVALIDATED, active), AudioError::Reset);
        assert_eq!(reopen(AUDCLNT_E_DEVICE_IN_USE, active), AudioError::InUse);
        for state in LEFT {
            assert_eq!(reopen(AUDCLNT_E_DEVICE_INVALIDATED, Some(state)), AudioError::Gone);
        }
    }

    #[test]
    fn errors_map_as_research_r7() {
        let e = |code: HRESULT| windows::core::Error::from(code);
        assert_eq!(
            error(Side::Input, false, &e(AUDCLNT_E_DEVICE_INVALIDATED)),
            AudioError::Gone
        );
        assert_eq!(error(Side::Output, false, &e(NOT_FOUND)), AudioError::Gone);
        assert_eq!(error(Side::Input, true, &e(AUDCLNT_E_DEVICE_IN_USE)), AudioError::InUse);
        assert_eq!(
            error(Side::Output, true, &e(AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED)),
            AudioError::InUse
        );
        assert_eq!(
            error(Side::Output, true, &e(AUDCLNT_E_UNSUPPORTED_FORMAT)),
            AudioError::Format
        );
        assert_eq!(error(Side::Input, false, &e(E_ACCESSDENIED)), AudioError::Blocked);
        // A shared open refused because another app holds the device alone is in use too.
        assert_eq!(
            error(Side::Input, false, &e(AUDCLNT_E_DEVICE_IN_USE)),
            AudioError::InUse
        );
        // A shared open never reports format: that is a failure there.
        assert!(matches!(
            error(Side::Output, false, &e(AUDCLNT_E_UNSUPPORTED_FORMAT)),
            AudioError::Failed(_)
        ));
        assert!(matches!(
            error(Side::Output, false, &e(E_ACCESSDENIED)),
            AudioError::Failed(_)
        ));
    }
}
