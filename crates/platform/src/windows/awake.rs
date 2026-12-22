//! The displays kept on by a power request of the process (device preview research R19). Windows
//! shows it, with its reason, in `powercfg /requests`.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Power::{PowerCreateRequest, PowerRequestDisplayRequired, PowerSetRequest};
use windows_sys::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows_sys::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use winit::window::Window;

pub(crate) struct DisplayGuard {
    _request: Option<Request>,
}

impl DisplayGuard {
    pub(crate) fn new(_window: &Window) -> Self {
        let request = Request::new();
        if let Err(e) = &request {
            log::warn!("cannot keep the displays on: {e}");
        }
        Self { _request: request.ok() }
    }
}

/// A display request in force; closing its handle ends it.
struct Request(HANDLE);

impl Request {
    fn new() -> std::io::Result<Self> {
        let mut reason: Vec<u16> = "Preview playing".encode_utf16().chain([0]).collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_mut_ptr(),
            },
        };
        // SAFETY: `context` and the string it points to outlive the call, which copies them.
        let handle = unsafe { PowerCreateRequest(&context) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        let request = Self(handle);
        // SAFETY: the handle is the live request made above.
        if unsafe { PowerSetRequest(request.0, PowerRequestDisplayRequired) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(request)
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_takes_the_request() {
        assert!(Request::new().is_ok());
    }
}
