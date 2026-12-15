//! A screen or window captured at the screen's full rate (direct link FR-043, research R21).
//!
//! Windows Graphics Capture on a Direct3D 11 device of the default adapter: a free-threaded frame
//! pool whose `FrameArrived` copies each picture (the window's client area, or all of it) into a
//! texture of this module's own, shareable by NT handle, wraps it as GStreamer's `D3D11Memory`
//! (GStreamer's Direct3D 11 library: no copy; `d3d12upload` then opens it in Direct3D 12 on the
//! GPU, its "11-to-12" copy) and hands it on with the time Windows composed it. The session's
//! `MinUpdateInterval` is half the frame period (at least 1 ms): without it Windows paces the
//! capture to about 60 a second, every third refresh of a 144 Hz screen.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use gst::glib;
use gst::glib::translate::{FromGlibPtrFull, ToGlibPtr};

use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{HSTRING, IInspectable, Interface, factory};

use crate::capture::{CropBox, GpuTarget, client_box, min_update_interval_100ns};

/// The pool's buffers: one being copied, one arriving.
const POOL_BUFFERS: i32 = 2;

/// Textures kept for reuse; more are made while GStreamer holds them all.
const SPARE_TEXTURES: usize = 4;

/// Whether this Windows has `GraphicsCaptureSession.MinUpdateInterval` (Windows 11 24H2).
pub fn full_rate() -> bool {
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

/// What the frame handler needs.
struct Frames {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    window: Option<(HWND, bool)>,
    spares: Arc<Spares>,
    wrapper: Wrapper,
    /// The pool's current size, recreated when the content's size changes.
    size: Mutex<SizeInt32>,
    stopped: AtomicBool,
}

// SAFETY: as `Spares`; the window handle is a plain identifier.
unsafe impl Send for Frames {}
unsafe impl Sync for Frames {}

/// An open capture; stops when dropped.
pub struct Capture {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    frames: Arc<Frames>,
}

// SAFETY: the session and the pool are agile WinRT objects (free-threaded pool).
unsafe impl Send for Capture {}
unsafe impl Sync for Capture {}

impl Capture {
    /// Starts capturing `target` for a `fps` output. `on_picture` runs on a system thread for each
    /// new picture (its buffer, size and composition time); `on_closed` once when the window
    /// closes or the screen leaves.
    pub fn start(
        target: GpuTarget,
        fps: u32,
        on_picture: impl Fn(gst::Buffer, (u32, u32), Instant) + Send + Sync + 'static,
        on_closed: impl Fn() + Send + Sync + 'static,
    ) -> windows::core::Result<Capture> {
        keep_mta();
        gst::init().map_err(|_| windows::core::Error::empty())?;
        let (device, context) = device()?;
        let wrapper = Wrapper::new(&device).ok_or_else(|| {
            log::error!("capture: GStreamer refused the Direct3D 11 device");
            windows::core::Error::empty()
        })?;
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
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            POOL_BUFFERS,
            size,
        )?;
        let frames = Arc::new(Frames {
            device,
            context,
            winrt,
            window,
            spares: Arc::default(),
            wrapper,
            size: Mutex::new(size),
            stopped: AtomicBool::new(false),
        });
        let handler = Arc::clone(&frames);
        pool.FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
            move |pool, _| {
                if let Some(pool) = pool.as_ref()
                    && !handler.stopped.load(Ordering::SeqCst)
                    && let Err(error) = handler.arrived(pool, &on_picture)
                {
                    log::debug!("capture: a picture was lost: {error}");
                }
                Ok(())
            },
        ))?;
        let closer = Arc::clone(&frames);
        item.Closed(&TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(
            move |_, _| {
                if !closer.stopped.load(Ordering::SeqCst) {
                    log::info!("capture: the item closed");
                    on_closed();
                }
                Ok(())
            },
        ))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsBorderRequired(false);
        session.SetIsCursorCaptureEnabled(true)?;
        if full_rate() {
            let interval = min_update_interval_100ns(fps);
            session.SetMinUpdateInterval(TimeSpan { Duration: interval })?;
            log::info!(
                "capture: {target:?} at {fps} fps, MinUpdateInterval {} us",
                interval / 10
            );
        }
        session.StartCapture()?;
        Ok(Capture { session, pool, frames })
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
    fn arrived(
        &self,
        pool: &Direct3D11CaptureFramePool,
        on_picture: &dyn Fn(gst::Buffer, (u32, u32), Instant),
    ) -> windows::core::Result<()> {
        let frame = pool.TryGetNextFrame()?;
        let composed = frame.SystemRelativeTime()?;
        let arrived = super::instant_at_qpc_100ns(u64::try_from(composed.Duration).unwrap_or(0));
        let content = frame.ContentSize()?;
        {
            let mut size = self.size.lock().unwrap_or_else(|e| e.into_inner());
            if content.Width > 0 && content.Height > 0 && (content.Width, content.Height) != (size.Width, size.Height) {
                // The next frames come at the new size; this one is cropped to what it holds.
                pool.Recreate(
                    &self.winrt,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    POOL_BUFFERS,
                    content,
                )?;
                *size = content;
            }
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface is a live Direct3D 11 texture of this device.
        let surface: ID3D11Texture2D = unsafe { access.GetInterface() }?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: the out pointer is to a local.
        unsafe { surface.GetDesc(&mut desc) };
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
        // A minimized window gives empty frames.
        let Some(crop) = crop.filter(|c| c.right > c.left && c.bottom > c.top) else {
            let _ = frame.Close();
            return Ok(());
        };
        let (out_width, out_height) = (crop.right - crop.left, crop.bottom - crop.top);
        let texture = self.spares.take(&self.device, out_width, out_height)?;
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
        let _ = frame.Close();
        let size = (out_width, out_height);
        let lent = Lent {
            texture: Some(texture),
            size,
            spares: Arc::clone(&self.spares),
        };
        match self.wrapper.wrap(lent) {
            Some(buffer) => on_picture(buffer, size, arrived),
            None => log::debug!("capture: GStreamer refused a picture"),
        }
        Ok(())
    }
}

/// A Direct3D 11 device of the default adapter (GStreamer's Direct3D 12 elements use the same,
/// so its textures open there without a copy through system memory), its context protected for
/// use from several threads.
fn device() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // SAFETY: the out pointers are to locals; no adapter, the default hardware driver.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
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
