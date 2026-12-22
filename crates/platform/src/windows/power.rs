//! The display hold on Windows: a power request, not tied to a thread (unlike
//! `SetThreadExecutionState`).

use std::sync::Arc;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired, PowerSetRequest,
};
use windows::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use windows::core::PWSTR;
use winit::window::Window;

pub(crate) struct Hold(Option<HANDLE>);

// SAFETY: a power request handle is a plain kernel handle, usable from any thread.
unsafe impl Send for Hold {}

impl Hold {
    pub(crate) fn new(reason: &str) -> Hold {
        let mut text: Vec<u16> = reason.encode_utf16().chain(std::iter::once(0)).collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(text.as_mut_ptr()),
            },
        };
        // SAFETY: the context and its string outlive the call (the system copies the string).
        let handle = match unsafe { PowerCreateRequest(&raw const context) } {
            Ok(handle) => handle,
            Err(error) => {
                log::warn!("power: no request to keep the screens on: {error}");
                return Hold(None);
            }
        };
        for kind in [PowerRequestDisplayRequired, PowerRequestSystemRequired] {
            // SAFETY: a live power request handle.
            if let Err(error) = unsafe { PowerSetRequest(handle, kind) } {
                log::warn!("power: the request {kind:?} was refused: {error}");
            }
        }
        Hold(Some(handle))
    }

    /// Nothing on Windows: the power request already keeps the displays on.
    pub(crate) fn keep_surface(&mut self, _window: Option<&Arc<Window>>) {}
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            // SAFETY: the handle is live and owned here; clearing an unset request only fails.
            unsafe {
                let _ = PowerClearRequest(handle, PowerRequestDisplayRequired);
                let _ = PowerClearRequest(handle, PowerRequestSystemRequired);
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_takes_the_request() {
        assert!(Hold::new("CapturaX: test").0.is_some());
    }
}
