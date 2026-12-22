//! Preview images of screens and windows (recording research R21).
//!
//! A scheduler thread hands the items whose turn has come ([`due_items`]) to four capture
//! threads and waits for them before the next round. Each capture thread owns a Direct3D 11
//! device and takes one Windows Graphics Capture frame per item: a one-buffer free-threaded frame
//! pool, the session without the border or the cursor, the frame copied to a staging texture and
//! shrunk on the CPU ([`shrink_bgra`]).

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{IInspectable, Interface, factory};

use super::audio::Com;
use crate::capture::{Rgba, THUMBNAIL_PERIOD, Thumbnail, WindowState, due_items, screens, shrink_bgra, window_state};

/// How many items are captured at the same time.
const WORKERS: usize = 4;

/// How long an item may take to give its first frame; a minimized window gives none.
const FRAME_TIMEOUT: Duration = Duration::from_millis(500);

type OnImage = dyn Fn(Thumbnail, Rgba) + Send + Sync;

/// What the scheduler reads, shared with [`Thumbnails::set`] and its drop.
#[derive(Default)]
struct State {
    items: Vec<Thumbnail>,
    stop: bool,
}

pub(crate) struct Thumbnails {
    shared: Arc<(Mutex<State>, Condvar)>,
}

/// One capture: the item as given (for the callback) and the handle to capture.
struct Job {
    item: Thumbnail,
    target: Target,
}

#[derive(Clone, Copy)]
enum Target {
    Monitor(HMONITOR),
    Window(HWND),
}

// SAFETY: the handles are plain identifiers, valid on any thread.
unsafe impl Send for Target {}

impl Thumbnails {
    pub(crate) fn start(on_image: impl Fn(Thumbnail, Rgba) + Send + Sync + 'static) -> Self {
        let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let on_image: Arc<OnImage> = Arc::new(on_image);
        let scheduler = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name("thumbnails".into())
            .spawn(move || schedule(&scheduler, &on_image));
        if let Err(error) = spawned {
            log::warn!("thumbnails: cannot start the worker: {error}");
        }
        Self { shared }
    }

    pub(crate) fn set(&self, items: Vec<Thumbnail>) {
        let (state, wake) = &*self.shared;
        state.lock().unwrap_or_else(|poison| poison.into_inner()).items = items;
        wake.notify_all();
    }
}

impl Drop for Thumbnails {
    fn drop(&mut self) {
        let (state, wake) = &*self.shared;
        state.lock().unwrap_or_else(|poison| poison.into_inner()).stop = true;
        wake.notify_all();
    }
}

/// The scheduler: waits while there is nothing to do, then runs each round's due items on the
/// capture threads (started with the first round, ended with the scheduler).
fn schedule(shared: &(Mutex<State>, Condvar), on_image: &Arc<OnImage>) {
    let (state, wake) = shared;
    let mut last: HashMap<Thumbnail, Instant> = HashMap::new();
    let mut workers: Option<(Sender<Job>, Receiver<()>)> = None;
    loop {
        let due = {
            let mut guard = state.lock().unwrap_or_else(|poison| poison.into_inner());
            loop {
                if guard.stop {
                    return;
                }
                last.retain(|item, _| guard.items.contains(item));
                let (due, wait) = due_items(&guard.items, &last, Instant::now(), THUMBNAIL_PERIOD);
                if !due.is_empty() {
                    break due;
                }
                guard = match wait {
                    Some(wait) => wake
                        .wait_timeout(guard, wait)
                        .map_or_else(|poison| poison.into_inner().0, |(guard, _)| guard),
                    None => wake.wait(guard).unwrap_or_else(|poison| poison.into_inner()),
                };
            }
        };
        let tried = Instant::now();
        let jobs = jobs(due.iter().cloned());
        for item in due {
            last.insert(item, tried);
        }
        if jobs.is_empty() {
            continue;
        }
        let (send, done) = workers.get_or_insert_with(|| start_workers(on_image));
        let count = jobs.len();
        for job in jobs {
            if send.send(job).is_err() {
                return;
            }
        }
        for _ in 0..count {
            if done.recv().is_err() {
                return;
            }
        }
    }
}

/// The handles to capture; a screen is found by its device path among the current screens and
/// left out when it is not there.
fn jobs(items: impl Iterator<Item = Thumbnail>) -> Vec<Job> {
    let mut monitors: Option<HashMap<String, u64>> = None;
    items
        .filter_map(|item| {
            let target = match &item {
                // A minimized window gives no frame (it would hold a capture thread for the whole
                // timeout) and a closed one cannot be captured; its card shows the app icon.
                Thumbnail::Window(handle) => match window_state(*handle)? {
                    WindowState::Normal => Target::Window(HWND(*handle as *mut _)),
                    WindowState::Minimized => return None,
                },
                Thumbnail::Screen(path) => {
                    let monitors = monitors.get_or_insert_with(|| {
                        screens()
                            .into_iter()
                            .map(|screen| (screen.path, screen.handle))
                            .collect()
                    });
                    Target::Monitor(HMONITOR(*monitors.get(path)? as *mut _))
                }
            };
            Some(Job { item, target })
        })
        .collect()
}

/// The capture threads, pulling jobs from one queue and reporting each one done.
fn start_workers(on_image: &Arc<OnImage>) -> (Sender<Job>, Receiver<()>) {
    let (send, jobs) = channel::<Job>();
    let (report, done) = channel();
    let jobs = Arc::new(Mutex::new(jobs));
    for index in 0..WORKERS {
        let (jobs, report, on_image) = (Arc::clone(&jobs), report.clone(), Arc::clone(on_image));
        let spawned = std::thread::Builder::new()
            .name(format!("thumbnail-{index}"))
            .spawn(move || capture_jobs(&jobs, &report, &*on_image));
        if let Err(error) = spawned {
            log::warn!("thumbnails: cannot start a capture thread: {error}");
        }
    }
    (send, done)
}

fn capture_jobs(jobs: &Mutex<Receiver<Job>>, report: &Sender<()>, on_image: &OnImage) {
    let _com = Com::init();
    let mut device: Option<Device> = None;
    loop {
        let Ok(job) = jobs.lock().unwrap_or_else(|poison| poison.into_inner()).recv() else {
            return;
        };
        if device.is_none() {
            device = Device::new()
                .inspect_err(|error| log::warn!("thumbnails: no Direct3D 11 device: {error}"))
                .ok();
        }
        if let Some(device) = &device {
            match device.capture(job.target) {
                Ok(Some(image)) => on_image(job.item, image),
                Ok(None) => log::debug!("thumbnails: no frame from {:?}", job.item),
                Err(error) => log::debug!("thumbnails: {:?}: {error}", job.item),
            }
        }
        if report.send(()).is_err() {
            return;
        }
    }
}

/// A Direct3D 11 device with its immediate context, and the same device as WinRT sees it.
struct Device {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
}

impl Device {
    fn new() -> windows::core::Result<Self> {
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
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: `dxgi` is a live DXGI device.
        let winrt = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;
        Ok(Self { device, context, winrt })
    }

    /// One frame of `target`, shrunk; None when it gives no frame in time.
    fn capture(&self, target: Target) -> windows::core::Result<Option<Rgba>> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: the handle may be stale; the call then fails, it does not misbehave.
        let item: GraphicsCaptureItem = unsafe {
            match target {
                Target::Monitor(monitor) => interop.CreateForMonitor(monitor),
                Target::Window(window) => interop.CreateForWindow(window),
            }
        }?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &self.winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            1,
            item.Size()?,
        )?;
        let (arrived, frame_ready) = channel();
        let arrived = Mutex::new(arrived);
        pool.FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
            move |_, _| {
                let _ = arrived.lock().map(|arrived| arrived.send(()));
                Ok(())
            },
        ))?;
        let session = pool.CreateCaptureSession(&item)?;
        // Both need Windows 10 2004 or later; an older system shows the border and the cursor.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(false);
        session.StartCapture()?;
        let image = match frame_ready.recv_timeout(FRAME_TIMEOUT) {
            Ok(()) => self.read(&pool),
            Err(_) => Ok(None),
        };
        close(&session, &pool);
        image
    }

    /// The pool's frame copied to the CPU and shrunk.
    fn read(&self, pool: &Direct3D11CaptureFramePool) -> windows::core::Result<Option<Rgba>> {
        let frame = pool.TryGetNextFrame()?;
        let content = frame.ContentSize()?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface is a live Direct3D 11 texture of this device.
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: the out pointer is to a local.
        unsafe { texture.GetDesc(&mut desc) };
        let width = u32::try_from(content.Width).unwrap_or(0).min(desc.Width);
        let height = u32::try_from(content.Height).unwrap_or(0).min(desc.Height);
        if width == 0 || height == 0 {
            return Ok(None);
        }
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..desc
        };
        let mut staging = None;
        // SAFETY: the description is complete and the out pointer is to a local.
        unsafe { self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }?;
        let staging = staging.ok_or_else(windows::core::Error::empty)?;
        let region = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: width,
            bottom: height,
            back: 1,
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: both textures belong to this device, the region lies within both, and only this
        // thread uses the immediate context.
        unsafe {
            self.context
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, &texture, 0, Some(&region));
            self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        }
        let pitch = mapped.RowPitch as usize;
        // SAFETY: a mapped staging texture is `RowPitch × height` readable bytes until `Unmap`;
        // the last row needs only its pixels.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                mapped.pData.cast::<u8>(),
                pitch * (height as usize - 1) + width as usize * 4,
            )
        };
        let image = shrink_bgra(bytes, width, height, pitch);
        // SAFETY: mapped above; `bytes` is not used past this point.
        unsafe { self.context.Unmap(&staging, 0) };
        let _ = frame.Close();
        Ok(Some(image))
    }
}

fn close(session: &GraphicsCaptureSession, pool: &Direct3D11CaptureFramePool) {
    let _ = session.Close();
    let _ = pool.Close();
}
