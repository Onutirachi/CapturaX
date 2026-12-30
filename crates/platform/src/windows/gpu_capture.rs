//! A screen or window captured at the screen's full rate (direct link FR-043, research R21).
//!
//! Windows Graphics Capture on a Direct3D 11 device of the card asked for (the encoder's,
//! compatibility FR-004), which may be another than the screen's: a free-threaded frame
//! pool whose `FrameArrived` copies each picture (the window's client area, or all of it) into a
//! texture of this module's own, shareable by NT handle, wraps it as GStreamer's `D3D11Memory`
//! (GStreamer's Direct3D 11 library: no copy; `d3d12upload` then opens it in Direct3D 12 on the
//! GPU, its "11-to-12" copy) and hands it on with the time Windows composed it. The session's
//! `MinUpdateInterval` is half the frame period (at least 1 ms): without it Windows paces the
//! capture to about 60 a second, every third refresh of a 144 Hz screen.
//!
//! A watcher thread per capture (hardening research R4, R6) reads every [`WATCH_EVERY`] whether the
//! Direct3D 11 device was lost (a driver reset or update: the capture then ends as a closed source,
//! and the screen hub opens it again) and, for a window, whether its app is the one in front: the
//! mouse pointer is captured only then, as OBS does. The capture asks Windows once per run for
//! capture without the yellow border (R7).
//!
//! On a screen in HDR the pool gives half-float pictures, and [`super::hdr`] draws them into the
//! same 8-bit texture instead of the copy (compatibility FR-010, research R6). The watcher reads
//! the screen's state too (a window's is the screen it is on) and makes the pool again when it
//! changes.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use gst::glib;
use gst::glib::translate::{FromGlibPtrFull, ToGlibPtr};

use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind, GraphicsCaptureItem,
    GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsIconic};
use windows::core::{HSTRING, IInspectable, Interface, factory};

use super::hdr;
use crate::capture::{CropBox, GpuTarget, client_box, min_update_interval_100ns, only_caption};

/// The pool's buffers: one being copied, one arriving.
const POOL_BUFFERS: i32 = 2;

/// Textures kept for reuse; more are made while GStreamer holds them all.
const SPARE_TEXTURES: usize = 4;

/// How often the watcher reads the device and the window in front (OBS checks the cursor's window
/// at its frame rate; a quarter second is the screen hub's window check).
const WATCH_EVERY: Duration = Duration::from_millis(250);

/// Asks Windows once per run for capture without the yellow border, and logs its answer.
fn ask_borderless() {
    static ASKED: OnceLock<()> = OnceLock::new();
    ASKED.get_or_init(|| {
        let present = ApiInformation::IsMethodPresent(
            &HSTRING::from("Windows.Graphics.Capture.GraphicsCaptureAccess"),
            &HSTRING::from("RequestAccessAsync"),
        )
        .unwrap_or(false);
        if !present {
            log::info!("capture: borderless access cannot be asked on this Windows");
            return;
        }
        match GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
            .and_then(|ask| ask.join())
        {
            Ok(status) => log::info!("capture: borderless access {status:?}"),
            Err(error) => log::warn!("capture: borderless access not given: {error}"),
        }
    });
}

/// The process of a window, 0 when it cannot be read.
fn process_of(hwnd: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: a stale handle gives 0; the out pointer is to a local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut process)) };
    process
}

/// Whether the window in front belongs to `process`.
fn in_front(process: u32) -> bool {
    // SAFETY: no preconditions.
    let front = unsafe { GetForegroundWindow() };
    process != 0 && !front.is_invalid() && process_of(front) == process
}

/// Whether this Windows has `GraphicsCaptureSession.MinUpdateInterval` (Windows 11 24H2).
pub(crate) fn full_rate() -> bool {
    static PRESENT: OnceLock<bool> = OnceLock::new();
    *PRESENT.get_or_init(|| {
        let present = ApiInformation::IsPropertyPresent(
            &HSTRING::from("Windows.Graphics.Capture.GraphicsCaptureSession"),
            &HSTRING::from("MinUpdateInterval"),
        )
        .unwrap_or(false);
        log::info!("capture: MinUpdateInterval present: {present}");
        present
    })
}

/// Keeps the process's multithreaded apartment for the whole run, so any thread may create and
/// drop the capture's WinRT objects (they are agile) without initializing COM itself.
fn keep_mta() {
    static KEPT: OnceLock<()> = OnceLock::new();
    KEPT.get_or_init(|| {
        // SAFETY: no preconditions; the cookie is never released, on purpose.
        if let Err(error) = unsafe { CoIncrementMTAUsage() } {
            log::warn!("capture: CoIncrementMTAUsage failed: {error}");
        }
    });
}

#[link(name = "gstd3d11-1.0")]
unsafe extern "C" {
    fn gst_d3d11_memory_init_once();
    fn gst_d3d11_device_new_wrapped(device: *mut c_void) -> *mut gst::ffi::GstObject;
    fn gst_d3d11_device_lock(device: *mut gst::ffi::GstObject);
    fn gst_d3d11_device_unlock(device: *mut gst::ffi::GstObject);
    fn gst_d3d11_context_new(device: *mut gst::ffi::GstObject) -> *mut gst::ffi::GstContext;
    fn gst_d3d11_allocator_alloc_wrapped(
        allocator: *mut gst::ffi::GstAllocator,
        device: *mut gst::ffi::GstObject,
        texture: *mut c_void,
        size: usize,
        user_data: glib::ffi::gpointer,
        notify: glib::ffi::GDestroyNotify,
    ) -> *mut gst::ffi::GstMemory;
}

/// A texture lent to GStreamer: back to the capture's spares when GStreamer frees its memory.
struct Lent {
    texture: Option<ID3D11Texture2D>,
    size: (u32, u32),
    spares: Arc<Spares>,
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let Some(texture) = self.texture.take() {
            self.spares.give_back(texture, self.size.0, self.size.1);
        }
    }
}

/// GStreamer's side of the capture's device: its `GstD3D11Device` and the `D3D11Memory`
/// allocator.
struct Wrapper {
    device: gst::Object,
    allocator: gst::Allocator,
}

// SAFETY: GStreamer objects are thread-safe.
unsafe impl Send for Wrapper {}
unsafe impl Sync for Wrapper {}

impl Wrapper {
    fn new(device: &ID3D11Device) -> Option<Wrapper> {
        // SAFETY: no preconditions; registers the `D3D11Memory` allocator once.
        unsafe { gst_d3d11_memory_init_once() };
        let allocator = gst::Allocator::find(Some("D3D11Memory"))?;
        // SAFETY: a live device; GStreamer takes its own reference.
        let wrapped = unsafe { gst_d3d11_device_new_wrapped(device.as_raw()) };
        if wrapped.is_null() {
            return None;
        }
        // SAFETY: a new full reference.
        let device = unsafe { gst::Object::from_glib_full(wrapped) };
        Some(Wrapper { device, allocator })
    }

    /// The context that gives the device to a pipeline (`gst.d3d11.device.handle`).
    fn context(&self) -> gst::Context {
        // SAFETY: a live `GstD3D11Device`; the context, a new full reference, takes its own.
        unsafe { gst::Context::from_glib_full(gst_d3d11_context_new(self.device.to_glib_none().0)) }
    }

    /// Runs `draw`, several calls on the device's `context` that belong together, with GStreamer's
    /// elements and Media Foundation's encoders kept out of it.
    fn alone<T>(&self, context: &ID3D11DeviceContext, draw: impl FnOnce() -> T) -> windows::core::Result<T> {
        let multithread: ID3D11Multithread = context.cast()?;
        // SAFETY: a live device and context; each lock is released once, by this thread.
        unsafe {
            gst_d3d11_device_lock(self.device.to_glib_none().0);
            multithread.Enter();
        }
        let drawn = draw();
        // SAFETY: as above.
        unsafe {
            multithread.Leave();
            gst_d3d11_device_unlock(self.device.to_glib_none().0);
        }
        Ok(drawn)
    }

    /// The lent texture as a buffer of one `D3D11Memory`, without a copy; None when GStreamer
    /// refuses it.
    fn wrap(&self, lent: Lent) -> Option<gst::Buffer> {
        let texture = lent.texture.as_ref()?.as_raw();
        let bytes = lent.size.0 as usize * lent.size.1 as usize * 4;
        unsafe extern "C" fn release(lent: glib::ffi::gpointer) {
            // SAFETY: the pointer made by `Box::into_raw` below, released once by GStreamer.
            drop(unsafe { Box::from_raw(lent.cast::<Lent>()) });
        }
        let lent = Box::into_raw(Box::new(lent)).cast::<c_void>();
        // SAFETY: the texture belongs to the wrapped device and lives while `lent` does;
        // GStreamer adds its own reference to it and calls `release` once, when the memory is
        // freed. On a refusal (null) `lent` is left alone: a leak, never a double free.
        let memory = unsafe {
            gst_d3d11_allocator_alloc_wrapped(
                ToGlibPtr::<*mut gst::ffi::GstAllocator>::to_glib_none(&self.allocator).0,
                self.device.to_glib_none().0,
                texture,
                bytes,
                lent,
                Some(release),
            )
        };
        if memory.is_null() {
            return None;
        }
        let mut buffer = gst::Buffer::new();
        // SAFETY: a new full reference.
        buffer
            .get_mut()?
            .append_memory(unsafe { gst::Memory::from_glib_full(memory) });
        Some(buffer)
    }
}

/// Textures free for the next pictures, all of the last size asked for.
#[derive(Default)]
struct Spares {
    free: Mutex<(u32, u32, Vec<ID3D11Texture2D>)>,
}

// SAFETY: Direct3D 11 devices and textures are free-threaded (the device's context is protected
// by `ID3D11Multithread`); only references to them are held.
unsafe impl Send for Spares {}
unsafe impl Sync for Spares {}

impl Spares {
    fn give_back(&self, texture: ID3D11Texture2D, width: u32, height: u32) {
        let mut free = self.free.lock().unwrap_or_else(|e| e.into_inner());
        if (free.0, free.1) == (width, height) && free.2.len() < SPARE_TEXTURES {
            free.2.push(texture);
        }
    }

    fn take(&self, device: &ID3D11Device, width: u32, height: u32) -> windows::core::Result<ID3D11Texture2D> {
        {
            let mut free = self.free.lock().unwrap_or_else(|e| e.into_inner());
            if (free.0, free.1) != (width, height) {
                *free = (width, height, Vec::new());
            }
            if let Some(texture) = free.2.pop() {
                return Ok(texture);
            }
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            // Opened by Direct3D 12 through an NT handle (GStreamer's 11-to-12 copy).
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        };
        let mut texture = None;
        // SAFETY: the description is complete and the out pointer is to a local.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }?;
        texture.ok_or_else(windows::core::Error::empty)
    }
}

/// The size and format of the pool's pictures.
struct Shape {
    size: SizeInt32,
    format: DirectXPixelFormat,
}

/// What the frame handler needs.
struct Frames {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    window: Option<(HWND, bool)>,
    spares: Arc<Spares>,
    wrapper: Wrapper,
    /// What the pool gives now; it is made again when the content's size or the screen's HDR
    /// changes.
    shape: Mutex<Shape>,
    /// The HDR shader, made the first time a screen is in HDR; None when it cannot be.
    converter: OnceLock<Option<hdr::Converter>>,
    /// The capture's screen, and its HDR white level when last read. Locked before `shape`.
    screen: Mutex<(hdr::Reader, Option<f32>)>,
    /// What a half-float picture is divided by, an `f32`'s bits: the HDR screen's white level, 1 on
    /// any other.
    white: AtomicU32,
    /// The window was minimized at the last picture: the first ones after its restore may still
    /// hold only its caption.
    restoring: AtomicBool,
    /// A lost picture was told: the next ones only in the detailed log.
    lost: AtomicBool,
    stopped: AtomicBool,
}

// SAFETY: as `Spares`; the window handle is a plain identifier.
unsafe impl Send for Frames {}
unsafe impl Sync for Frames {}

/// The Direct3D 11 device a capture works on, made before it so the pipeline can take it too.
pub(crate) struct Device {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    wrapper: Wrapper,
    card: i64,
}

// SAFETY: as `Spares`.
unsafe impl Send for Device {}

impl Device {
    /// On the graphics card `card`; on the default one for None and for a card that cannot be had
    /// (its identifier changes when its driver restarts).
    pub(crate) fn new(card: Option<i64>) -> windows::core::Result<Device> {
        gst::init().map_err(|_| windows::core::Error::empty())?;
        let asked = card.and_then(|luid| {
            super::cards::adapter(luid)
                .and_then(|adapter| device(Some(&adapter)))
                .inspect_err(|error| log::warn!("capture: card {luid:#x} cannot be used, the default instead: {error}"))
                .ok()
        });
        let (device, context) = match asked {
            Some(made) => made,
            None => device(None)?,
        };
        // SAFETY: plain queries on a live device.
        let card = unsafe { device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc() }?.AdapterLuid;
        let wrapper = Wrapper::new(&device).ok_or_else(|| {
            log::error!("capture: GStreamer refused the Direct3D 11 device");
            windows::core::Error::empty()
        })?;
        Ok(Device {
            device,
            context,
            wrapper,
            card: super::cards::luid(card),
        })
    }

    pub(crate) fn card(&self) -> i64 {
        self.card
    }

    /// The device as GStreamer's context, for the pipeline the pictures go to.
    pub(crate) fn gst_context(&self) -> gst::Context {
        self.wrapper.context()
    }
}

/// An open capture; stops when dropped.
pub(crate) struct Capture {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    frames: Arc<Frames>,
    limited: bool,
}

/// Whether Windows took the `option` of a capture; one it refuses is told in the log, and the capture goes on
/// without it (source fixes FR-009; WebRTC `wgc_capture_session.cc`, OBS `winrt-capture.cpp` for the interval).
fn taken(option: &str, set: windows::core::Result<()>) -> bool {
    set.inspect_err(|error| log::warn!("capture: Windows refused {option}: {error}"))
        .is_ok()
}

/// Whether the capture is limited to about 60 pictures a second, by what Windows answered to its
/// `MinUpdateInterval`. Refused, a window goes on limited; a screen's capture ends, as desktop duplication
/// gives its full rate (source fixes FR-009, research R10).
fn limited(window: bool, set: windows::core::Result<()>) -> windows::core::Result<bool> {
    match window {
        true => Ok(!taken("the full rate", set)),
        false => set.map(|()| false),
    }
}

// SAFETY: the session and the pool are agile WinRT objects (free-threaded pool).
unsafe impl Send for Capture {}
unsafe impl Sync for Capture {}

impl Capture {
    /// Starts capturing `target` on `device` for a `fps` output (None: at Windows' own pace). `on_picture` runs on a system
    /// thread for each new picture (its buffer, size and composition time); `on_closed` once when the window
    /// closes or the screen leaves.
    pub(crate) fn start(
        device: Device,
        target: GpuTarget,
        fps: Option<u32>,
        on_picture: impl Fn(gst::Buffer, (u32, u32), Instant) + Send + Sync + 'static,
        on_closed: impl Fn() + Send + Sync + 'static,
    ) -> windows::core::Result<Capture> {
        keep_mta();
        ask_borderless();
        let closed = Arc::new(AtomicBool::new(false));
        let on_closed: Arc<dyn Fn() + Send + Sync> = {
            let closed = Arc::clone(&closed);
            Arc::new(move || {
                if !closed.swap(true, Ordering::SeqCst) {
                    on_closed();
                }
            })
        };
        let Device {
            device,
            context,
            wrapper,
            card: _,
        } = device;
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: `dxgi` is a live DXGI device.
        let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: the handle may be stale; the call then fails, it does not misbehave.
        let (item, window): (GraphicsCaptureItem, _) = unsafe {
            match target {
                GpuTarget::Monitor { handle } => (interop.CreateForMonitor(HMONITOR(handle as _))?, None),
                GpuTarget::Window { handle, title_bar } => {
                    let hwnd = HWND(handle as _);
                    (interop.CreateForWindow(hwnd)?, Some((hwnd, title_bar)))
                }
            }
        };
        let size = item.Size()?;
        let mut screen = hdr::Reader::new(match target {
            GpuTarget::Monitor { handle } => hdr::Place::Monitor(HMONITOR(handle as _)),
            GpuTarget::Window { handle, .. } => hdr::Place::Window(HWND(handle as _)),
        });
        let white = screen.white();
        let frames = Arc::new(Frames {
            device,
            context,
            winrt,
            window,
            spares: Arc::default(),
            wrapper,
            shape: Mutex::new(Shape {
                size,
                format: DirectXPixelFormat::B8G8R8A8UIntNormalized,
            }),
            converter: OnceLock::new(),
            screen: Mutex::new((screen, white)),
            white: AtomicU32::new(1f32.to_bits()),
            // SAFETY: any handle is accepted.
            restoring: AtomicBool::new(window.is_some_and(|(hwnd, _)| unsafe { IsIconic(hwnd) }.as_bool())),
            lost: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
        });
        let format = frames.format_for(white);
        frames.shape.lock().unwrap_or_else(|e| e.into_inner()).format = format;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&frames.winrt, format, POOL_BUFFERS, size)?;
        let handler = Arc::clone(&frames);
        pool.FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
            move |pool, _| {
                if let Some(pool) = pool.as_ref()
                    && !handler.stopped.load(Ordering::SeqCst)
                    && let Err(error) = handler.arrived(pool, &on_picture)
                {
                    handler.tell_lost(&error.to_string());
                }
                Ok(())
            },
        ))?;
        let closer = Arc::clone(&frames);
        let item_closed = Arc::clone(&on_closed);
        item.Closed(&TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(
            move |_, _| {
                if !closer.stopped.load(Ordering::SeqCst) {
                    log::info!("capture: the item closed");
                    item_closed();
                }
                Ok(())
            },
        ))?;
        let session = pool.CreateCaptureSession(&item)?;
        if let Err(error) = session.SetIsBorderRequired(false) {
            log::warn!("capture: the yellow border cannot be turned off: {error}");
        }
        // A window's pointer follows its app being in front (the watcher); a screen keeps it.
        let process = window.map_or(0, |(hwnd, _)| process_of(hwnd));
        let cursor = window.is_none() || in_front(process);
        // Refused, the pointer shows: the watcher tries again at the next change.
        let cursor = !taken("to set the pointer", session.SetIsCursorCaptureEnabled(cursor)) || cursor;
        let mut held = false;
        if let Some(fps) = fps.filter(|_| full_rate()) {
            let interval = min_update_interval_100ns(fps);
            let set = session.SetMinUpdateInterval(TimeSpan { Duration: interval });
            held = limited(window.is_some(), set)?;
            log::info!(
                "capture: {target:?} at {fps} fps, MinUpdateInterval {} us",
                interval / 10
            );
        }
        session.StartCapture()?;
        watch(
            Arc::clone(&frames),
            Watched {
                session: session.clone(),
                pool: pool.clone(),
            },
            window.map(|_| (process, cursor)),
            on_closed,
        );
        Ok(Capture {
            session,
            pool,
            frames,
            limited: held,
        })
    }

    /// Windows refused the full rate: about 60 pictures a second at most.
    pub(crate) fn limited(&self) -> bool {
        self.limited
    }
}

/// The capture, for the watcher thread.
struct Watched {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
}

// SAFETY: the session and the pool are agile WinRT objects (free-threaded pool).
unsafe impl Send for Watched {}

/// Starts the capture's watcher: every [`WATCH_EVERY`] until the capture stops, a lost device
/// ends it (`on_closed`), the pool follows the screen's HDR, and a window's pointer is captured
/// only while its app (`process`) is in front (`cursor`: whether it is now).
fn watch(frames: Arc<Frames>, watched: Watched, window: Option<(u32, bool)>, on_closed: Arc<dyn Fn() + Send + Sync>) {
    let spawned = std::thread::Builder::new().name("capture-watch".into()).spawn(move || {
        let mut cursor = window.map(|(_, on)| on);
        while !frames.stopped.load(Ordering::SeqCst) {
            std::thread::sleep(WATCH_EVERY);
            if frames.stopped.load(Ordering::SeqCst) {
                return;
            }
            // SAFETY: a plain query on a live device.
            if let Err(reason) = unsafe { frames.device.GetDeviceRemovedReason() } {
                log::warn!("capture: the graphics device was lost ({reason}); the capture ends");
                on_closed();
                return;
            }
            frames.look_at_screen(&watched.pool, false);
            if let (Some((process, _)), Some(shown)) = (window, cursor.as_mut()) {
                let front = in_front(process);
                if front != *shown {
                    *shown = front;
                    log::debug!("capture: the window's app {} in front: pointer {front}", process);
                    if let Err(error) = watched.session.SetIsCursorCaptureEnabled(front) {
                        log::debug!("capture: the pointer cannot follow: {error}");
                    }
                }
            }
        }
    });
    if let Err(error) = spawned {
        log::warn!("capture: no watcher thread: {error}");
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.frames.stopped.store(true, Ordering::SeqCst);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Frames {
    /// A picture was lost: the first one as a warning.
    fn tell_lost(&self, why: &str) {
        let level = match self.lost.swap(true, Ordering::Relaxed) {
            false => log::Level::Warn,
            true => log::Level::Debug,
        };
        log::log!(level, "capture: a picture was lost: {why}");
    }

    /// The pool's format for a screen of this HDR white level (None: not in HDR), which the next
    /// pictures are drawn with; in the log. 8 bits also when the shader cannot be made: Windows then
    /// cuts what is brighter than white.
    fn format_for(&self, white: Option<f32>) -> DirectXPixelFormat {
        let Some(white) = white else {
            log::info!("capture: the screen's HDR is off");
            // The half-float pictures still to come from the pool are not drawn for an HDR screen.
            self.white.store(1f32.to_bits(), Ordering::SeqCst);
            return DirectXPixelFormat::B8G8R8A8UIntNormalized;
        };
        let converter = self.converter.get_or_init(|| {
            hdr::Converter::new(&self.device)
                .inspect_err(|error| log::warn!("capture: no HDR shader, bright content is cut: {error}"))
                .ok()
        });
        log::info!(
            "capture: the screen's HDR is on, SDR white at {:.0} nits",
            white * hdr::REFERENCE_NITS
        );
        self.white.store(white.to_bits(), Ordering::SeqCst);
        match converter {
            Some(_) => DirectXPixelFormat::R16G16B16A16Float,
            None => DirectXPixelFormat::B8G8R8A8UIntNormalized,
        }
    }

    /// Reads the screen's HDR again and follows a change; with `if_moved` only when the window went
    /// to another screen.
    fn look_at_screen(&self, pool: &Direct3D11CaptureFramePool, if_moved: bool) {
        let mut screen = self.screen.lock().unwrap_or_else(|e| e.into_inner());
        if if_moved && !screen.0.moved() {
            return;
        }
        let white = screen.0.white();
        if white != screen.1 {
            screen.1 = white;
            if let Err(error) = self.follow_hdr(pool, white) {
                log::warn!("capture: the pool cannot follow the screen's HDR: {error}");
            }
        }
    }

    /// The screen's HDR or its white level changed. The pool is made again for the level alone too,
    /// so that a still screen is not left with a picture drawn for the old one.
    fn follow_hdr(&self, pool: &Direct3D11CaptureFramePool, white: Option<f32>) -> windows::core::Result<()> {
        let format = self.format_for(white);
        let mut shape = self.shape.lock().unwrap_or_else(|e| e.into_inner());
        pool.Recreate(&self.winrt, format, POOL_BUFFERS, shape.size)?;
        shape.format = format;
        Ok(())
    }

    fn arrived(
        &self,
        pool: &Direct3D11CaptureFramePool,
        on_picture: &dyn Fn(gst::Buffer, (u32, u32), Instant),
    ) -> windows::core::Result<()> {
        let frame = pool.TryGetNextFrame()?;
        let composed = frame.SystemRelativeTime()?;
        let arrived = super::instant_at_qpc_100ns(u64::try_from(composed.Duration).unwrap_or(0));
        let content = frame.ContentSize()?;
        // SAFETY: any handle is accepted.
        let minimized = || self.window.is_some_and(|(hwnd, _)| unsafe { IsIconic(hwnd) }.as_bool());
        // A minimized window gives empty frames, or its caption (a window that draws its own, as
        // Chrome): the last picture stays (recording FR-013), and the pool keeps its size for the
        // restore.
        if minimized() {
            self.restoring.store(true, Ordering::SeqCst);
            let _ = frame.Close();
            return Ok(());
        }
        // Before this picture is drawn: the watcher would leave a window dark until its next look.
        if self.window.is_some() {
            self.look_at_screen(pool, true);
        }
        {
            let mut shape = self.shape.lock().unwrap_or_else(|e| e.into_inner());
            if content.Width > 0 && content.Height > 0 && content != shape.size {
                // The next frames come at the new size; this one is cropped to what it holds.
                pool.Recreate(&self.winrt, shape.format, POOL_BUFFERS, content)?;
                shape.size = content;
            }
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface is a live Direct3D 11 texture of this device.
        let surface: ID3D11Texture2D = unsafe { access.GetInterface() }?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: the out pointer is to a local.
        unsafe { surface.GetDesc(&mut desc) };
        // The picture's own format: one from before a change may still come.
        let hdr = desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
        // In 8 bits, drawn for an HDR screen just found: too bright and cut. The last picture stays
        // until the pool made again gives one.
        let format = self.shape.lock().unwrap_or_else(|e| e.into_inner()).format;
        if !hdr && format == DirectXPixelFormat::R16G16B16A16Float {
            let _ = frame.Close();
            return Ok(());
        }
        let width = u32::try_from(content.Width).unwrap_or(0).min(desc.Width);
        let height = u32::try_from(content.Height).unwrap_or(0).min(desc.Height);
        let crop = match self.window {
            Some((hwnd, false)) => client_box(super::capture::client_in_frame(hwnd), width, height),
            _ => Some(CropBox {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            }),
        };
        // Read again after its area: it can be minimized between.
        let shown = if minimized() {
            self.restoring.store(true, Ordering::SeqCst);
            false
        } else {
            let caption = self.restoring.load(Ordering::SeqCst)
                && self
                    .window
                    .and_then(|(hwnd, _)| super::capture::client_in_frame(hwnd))
                    .zip(crop)
                    .is_some_and(|(client, crop)| only_caption(client, crop));
            if !caption {
                self.restoring.store(false, Ordering::SeqCst);
            }
            !caption
        };
        let Some(crop) = crop.filter(|c| shown && c.right > c.left && c.bottom > c.top) else {
            let _ = frame.Close();
            return Ok(());
        };
        let (out_width, out_height) = (crop.right - crop.left, crop.bottom - crop.top);
        let texture = self.spares.take(&self.device, out_width, out_height)?;
        if let Some(converter) = self.converter.get().and_then(Option::as_ref).filter(|_| hdr) {
            let white = f32::from_bits(self.white.load(Ordering::SeqCst));
            self.wrapper
                .alone(&self.context, || {
                    converter.convert(&self.context, &surface, &texture, crop, white)
                })
                .flatten()
                .inspect_err(|error| {
                    static TOLD: Once = Once::new();
                    TOLD.call_once(|| log::warn!("capture: an HDR picture cannot be converted: {error}"));
                })?;
        } else {
            let region = D3D11_BOX {
                left: crop.left,
                top: crop.top,
                front: 0,
                right: crop.right,
                bottom: crop.bottom,
                back: 1,
            };
            // SAFETY: both textures belong to this device and the region lies within both; the
            // context is multithread protected (GStreamer uses it too).
            unsafe {
                self.context
                    .CopySubresourceRegion(&texture, 0, 0, 0, 0, &surface, 0, Some(&region));
            }
        }
        let _ = frame.Close();
        let size = (out_width, out_height);
        let lent = Lent {
            texture: Some(texture),
            size,
            spares: Arc::clone(&self.spares),
        };
        match self.wrapper.wrap(lent) {
            Some(buffer) => on_picture(buffer, size, arrived),
            None => self.tell_lost("GStreamer refused it"),
        }
        Ok(())
    }
}

/// A Direct3D 11 device of `adapter`, or of the default one (GStreamer's Direct3D 12 elements change
/// to the card of the pictures they get, so its textures open there without a copy through system
/// memory), its context protected for use from several threads.
fn device(adapter: Option<&IDXGIAdapter>) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // The type goes with a given adapter only as unknown.
    let kind = match adapter {
        Some(_) => D3D_DRIVER_TYPE_UNKNOWN,
        None => D3D_DRIVER_TYPE_HARDWARE,
    };
    // SAFETY: the out pointers are to locals; the adapter, when given, is live.
    unsafe {
        D3D11CreateDevice(
            adapter,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let (device, context) = device.zip(context).ok_or_else(windows::core::Error::empty)?;
    let multithread: ID3D11Multithread = context.cast()?;
    // SAFETY: a plain flag on a live context.
    unsafe {
        let _ = multithread.SetMultithreadProtected(true);
    }
    Ok((device, context))
}

#[cfg(test)]
mod tests {
    use gst::prelude::ObjectExt as _;

    use super::*;

    /// The error is invented: no report of a refusal was found.
    #[test]
    fn a_refused_option_does_not_end_a_windows_capture() {
        let refused = || Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        assert!(taken("an option", Ok(())));
        assert!(!taken("an option", refused()));
        assert_eq!(limited(true, Ok(())), Ok(false));
        assert_eq!(limited(true, refused()), Ok(true));
        // A screen has desktop duplication, at its full rate.
        assert_eq!(limited(false, Ok(())), Ok(false));
        assert!(limited(false, refused()).is_err());
    }

    /// The pipeline must work on the capture's own device (compatibility FR-009).
    #[test]
    fn the_context_gives_the_captures_own_device() {
        let Ok(device) = Device::new(None) else {
            // No graphics card.
            return;
        };
        let context = device.gst_context();
        assert_eq!(context.context_type(), "gst.d3d11.device.handle");
        assert_eq!(
            context.structure().get::<gst::Object>("device").unwrap(),
            device.wrapper.device
        );
    }

    /// Each card of this PC, the one GStreamer is told included; one that is not there gives the
    /// default. Nothing to see without a graphics card.
    #[test]
    fn the_device_is_on_the_card_asked_for() {
        let cards = crate::cards();
        for card in &cards {
            let device = Device::new(Some(card.luid)).unwrap();
            assert_eq!(device.card(), card.luid, "{}", card.name);
            assert_eq!(device.wrapper.device.property::<i64>("adapter-luid"), card.luid);
        }
        if let Some(default) = cards.first() {
            assert_eq!(Device::new(None).unwrap().card(), default.luid);
            assert_eq!(Device::new(Some(i64::MAX)).unwrap().card(), default.luid);
        }
    }
}
