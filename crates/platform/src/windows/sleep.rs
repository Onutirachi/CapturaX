//! How long the PC slept, from the system's own notices (reliability research R11). The callback
//! needs no window; Go's runtime registers the same one.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, WIN32_ERROR};
use windows::Win32::System::Power::{DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
};

use crate::sleep::Notices;

static NOTICES: Mutex<Notices> = Mutex::new(Notices::new());

fn notices() -> MutexGuard<'static, Notices> {
    NOTICES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn suspended() -> Duration {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        if let Err(error) = register() {
            log::warn!("power: the system will not tell when the PC sleeps: {error:?}");
        }
    });
    notices().total(super::uptime())
}

/// Asks for the notices until the process ends.
fn register() -> Result<(), WIN32_ERROR> {
    let mut parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(on_power),
        Context: std::ptr::null_mut(),
    };
    let mut registration = std::ptr::null_mut();
    // SAFETY: the parameters and the out pointer are locals that outlive the call, which copies the
    // parameters; the callback is a function of this program and uses no context.
    let result = unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            HANDLE((&raw mut parameters).cast()),
            &raw mut registration,
        )
    };
    if result == ERROR_SUCCESS { Ok(()) } else { Err(result) }
}

/// Runs on a thread of the system.
unsafe extern "system" fn on_power(_context: *const c_void, notice: u32, _setting: *const c_void) -> u32 {
    take(&mut notices(), notice, super::uptime());
    ERROR_SUCCESS.0
}

/// A power notice at `now`, on a clock that counts the sleep. A wake by the user sends two resumes,
/// a wake by the system only the automatic one: the first ends the sleep.
fn take(notices: &mut Notices, notice: u32, now: Duration) {
    match notice {
        PBT_APMSUSPEND => notices.begin(now),
        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => notices.end(now),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::PBT_APMPOWERSTATUSCHANGE;

    use super::*;

    fn after(notices: &[(u32, u64)]) -> Duration {
        let mut sleeps = Notices::new();
        for (notice, at) in notices {
            take(&mut sleeps, *notice, Duration::from_secs(*at));
        }
        sleeps.total(Duration::ZERO)
    }

    #[test]
    fn the_system_accepts_the_registration() {
        assert_eq!(register(), Ok(()));
    }

    #[test]
    fn a_sleep_counts_once_from_suspend_to_the_first_resume() {
        let user = [
            (PBT_APMSUSPEND, 100),
            (PBT_APMRESUMEAUTOMATIC, 160),
            (PBT_APMRESUMESUSPEND, 175),
        ];
        assert_eq!(after(&user), Duration::from_secs(60));
        assert_eq!(after(&user[..2]), Duration::from_secs(60));
        assert_eq!(after(&[user[0], user[2]]), Duration::from_secs(75));
    }

    #[test]
    fn sleeps_add_up_and_the_time_awake_does_not_count() {
        let two = [
            (PBT_APMSUSPEND, 100),
            (PBT_APMRESUMEAUTOMATIC, 160),
            (PBT_APMSUSPEND, 1000),
            (PBT_APMRESUMEAUTOMATIC, 1007),
        ];
        assert_eq!(after(&two), Duration::from_secs(67));
    }

    #[test]
    fn other_notices_and_a_resume_alone_count_nothing() {
        assert_eq!(after(&[(PBT_APMRESUMEAUTOMATIC, 500)]), Duration::ZERO);
        assert_eq!(after(&[(PBT_APMSUSPEND, 100)]), Duration::ZERO);
        let battery = [
            (PBT_APMSUSPEND, 100),
            (PBT_APMPOWERSTATUSCHANGE, 130),
            (PBT_APMRESUMEAUTOMATIC, 160),
        ];
        assert_eq!(after(&battery), Duration::from_secs(60));
    }
}
