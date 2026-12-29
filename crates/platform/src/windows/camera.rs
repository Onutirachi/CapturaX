//! Asks Windows which programs use a camera (device preview research R6), as Chromium does: Media
//! Foundation's error is the same for a device in use and for one that stopped answering.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::E_NOINTERFACE;
use windows::Win32::Media::MediaFoundation::{
    IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback, IMFSensorActivitiesReportCallback_Impl,
    IMFSensorActivityMonitor, IMFSensorActivityReport, MF_VERSION, MFSTARTUP_LITE,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HRESULT, Interface, PCSTR, PCWSTR, Ref, Result, implement, s, w};

use super::audio::Com;
pub(crate) use super::filter::current_format;

/// How long the reports may take; they came within 2 ms when probed.
const ANSWER_WITHIN: Duration = Duration::from_millis(500);

/// Windows lists a blocked camera; its privacy switch says that it is blocked (reliability R10).
pub(crate) fn blocked() -> Vec<crate::BlockedCamera> {
    Vec::new()
}

pub(crate) fn used_by_others(device_id: &str) -> bool {
    let Some(device) = device_id.strip_prefix("mf:").map(device_part) else {
        return false;
    };
    let device = device.to_owned();
    // A thread of its own: COM in the multithreaded apartment whatever the caller's is.
    let asked = std::thread::Builder::new()
        .name("camera-use".into())
        .spawn(move || {
            let _com = Com::init();
            ask(&device)
        })
        .map(|thread| thread.join());
    match asked {
        Ok(Ok(Ok(used))) => used,
        Ok(Ok(Err(e))) => {
            log::warn!("cannot ask which programs use the camera: {e}");
            false
        }
        _ => false,
    }
}

/// A symbolic link without its interface class: the same device has one per class.
fn device_part(link: &str) -> &str {
    link.split_once("#{").map_or(link, |(device, _)| device)
}

fn ask(device: &str) -> Result<bool> {
    let _started = MediaFoundation::start()?;
    let (used, reports) = channel();
    let callback: IMFSensorActivitiesReportCallback = Callback {
        device: device.to_owned(),
        used,
    }
    .into();
    let monitor = create_monitor(&callback)?;
    // SAFETY: a live interface, stopped below before it is released.
    unsafe { monitor.Start()? };
    let used = any_used(&reports, ANSWER_WITHIN);
    // SAFETY: as above.
    if let Err(e) = unsafe { monitor.Stop() } {
        log::debug!("camera activity monitor: {e}");
    }
    Ok(used)
}

/// True at the first report that says so. The answer comes in several reports, the first ones
/// possibly empty or partial, so one that does not say so decides nothing.
fn any_used(reports: &Receiver<bool>, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while let Ok(used) = reports.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        if used {
            return true;
        }
    }
    false
}

/// A system function before its signature is known.
type System = unsafe extern "system" fn() -> isize;

/// A function of a system library, looked up when needed: linked, the app would not start on a
/// Windows without the media features (the N editions). The library stays loaded.
fn function(library: PCWSTR, name: PCSTR) -> Result<System> {
    // SAFETY: NUL-terminated literals; only the system folder is searched.
    unsafe {
        let library = LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(library, name).ok_or_else(windows::core::Error::from_thread)
    }
}

/// Media Foundation started for the life of the guard: without it the monitor answers
/// `MF_E_SHUTDOWN`. Starts are counted, so GStreamer's own is not touched.
struct MediaFoundation;

impl MediaFoundation {
    fn start() -> Result<Self> {
        type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
        let startup = function(w!("mfplat.dll"), s!("MFStartup"))?;
        // SAFETY: `MFStartup`'s documented signature.
        unsafe { std::mem::transmute::<System, Startup>(startup)(MF_VERSION, MFSTARTUP_LITE).ok()? };
        Ok(Self)
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        type Shutdown = unsafe extern "system" fn() -> HRESULT;
        if let Ok(shutdown) = function(w!("mfplat.dll"), s!("MFShutdown")) {
            // SAFETY: `MFShutdown`'s documented signature; balances the successful start.
            let _ = unsafe { std::mem::transmute::<System, Shutdown>(shutdown)() };
        }
    }
}

fn create_monitor(callback: &IMFSensorActivitiesReportCallback) -> Result<IMFSensorActivityMonitor> {
    type Create = unsafe extern "system" fn(*mut core::ffi::c_void, *mut *mut core::ffi::c_void) -> HRESULT;
    let create = function(w!("mfsensorgroup.dll"), s!("MFCreateSensorActivityMonitor"))?;
    let mut monitor = std::ptr::null_mut();
    // SAFETY: the function's documented signature; the callback outlives the call and the monitor
    // takes its own reference; a success gives an owned interface.
    unsafe {
        std::mem::transmute::<System, Create>(create)(callback.as_raw(), &mut monitor).ok()?;
        if monitor.is_null() {
            return Err(E_NOINTERFACE.into());
        }
        Ok(IMFSensorActivityMonitor::from_raw(monitor))
    }
}

#[implement(IMFSensorActivitiesReportCallback)]
struct Callback {
    device: String,
    used: Sender<bool>,
}

impl IMFSensorActivitiesReportCallback_Impl for Callback_Impl {
    fn OnActivitiesReport(&self, reports: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let used = others_stream(reports.ok()?, &self.device)?;
        // The asker may have its answer and be gone.
        let _ = self.used.send(used);
        Ok(())
    }
}

/// Whether a report has a process other than this one streaming from the device.
fn others_stream(reports: &IMFSensorActivitiesReport, device: &str) -> Result<bool> {
    // SAFETY: calls on live interfaces given by the system.
    unsafe {
        for i in 0..reports.GetCount()? {
            let report = reports.GetActivityReport(i)?;
            if !device_part(&link_of(&report)?).eq_ignore_ascii_case(device) {
                continue;
            }
            for j in 0..report.GetProcessCount()? {
                let process = report.GetProcessActivity(j)?;
                let id = process.GetProcessId()?;
                if id != std::process::id() && process.GetStreamingState()?.as_bool() {
                    log::info!("camera in use by process {id}");
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

fn link_of(report: &IMFSensorActivityReport) -> Result<String> {
    let mut link = [0u16; 1024];
    let mut written = 0;
    // SAFETY: the buffer's length goes with it.
    unsafe { report.GetSymbolicLink(&mut link, &mut written)? };
    let end = link.iter().position(|&c| c == 0).unwrap_or(link.len());
    Ok(String::from_utf16_lossy(&link[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_is_the_link_without_its_class() {
        assert_eq!(
            device_part(r"\\?\usb#vid_32ed&pid_3201&mi_00#9&37ee7830&0&0000#{e5323777-f976}\global"),
            r"\\?\usb#vid_32ed&pid_3201&mi_00#9&37ee7830&0&0000"
        );
        assert_eq!(device_part("plain"), "plain");
    }

    #[test]
    fn a_report_without_the_device_does_not_decide() {
        let (send, reports) = channel();
        send.send(false).unwrap();
        send.send(true).unwrap();
        assert!(any_used(&reports, ANSWER_WITHIN));
        send.send(false).unwrap();
        assert!(!any_used(&reports, Duration::from_millis(10)), "no answer in time");
    }

    #[test]
    fn a_device_nobody_has_is_not_in_use() {
        assert!(!used_by_others(r"mf:\\?\usb#vid_0000&pid_0000#none#{0}\global"));
        assert!(!used_by_others("test"));
    }

    /// The system answers: an error would read as "not in use".
    #[test]
    #[ignore = "needs a Windows with the media features"]
    fn the_system_answers() {
        let _com = Com::init();
        assert!(!ask("none").unwrap());
    }
}
