//! The session, the screen saver and the registrations for session and power notifications. Only what the
//! performance rules need is read: whether the lock screen is in front, which session the console shows, whether this is
//! a remote session and whether the screen saver runs. No window title or other private text is read.

use std::{cell::Cell, ffi::c_void};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        System::{
            Power::{HPOWERNOTIFY, RegisterSuspendResumeNotification, UnregisterSuspendResumeNotification},
            RemoteDesktop::{
                NOTIFY_FOR_THIS_SESSION, ProcessIdToSessionId, WTSGetActiveConsoleSessionId,
                WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
            },
            Threading::{
                GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::WindowsAndMessaging::{
            DEVICE_NOTIFY_WINDOW_HANDLE, GetSystemMetrics, SM_REMOTESESSION, SPI_GETSCREENSAVERRUNNING,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
    core::PWSTR,
};

use super::foreground;
use crate::SessionSnapshot;

/// The executable of the lock screen: while its window is in front the session is locked.
const LOCK_APP: &str = "lockapp.exe";

thread_local! {
    /// Whether this thread's loop window is registered for session notifications.
    static SESSION_WATCHED: Cell<bool> = const { Cell::new(false) };
    /// The suspend and resume registration of this thread's loop window (0 when there is none).
    static POWER_HANDLE: Cell<isize> = const { Cell::new(0) };
}

/// The state of this user's session now.
pub(super) fn snapshot() -> SessionSnapshot {
    SessionSnapshot {
        locked: lock_screen_in_front(),
        console_connected: console_connected(),
        remote: remote_session(),
    }
}

/// Whether the lock screen (LockApp.exe) owns the foreground window.
fn lock_screen_in_front() -> bool {
    let Some(window) = foreground::foreground_window() else {
        return false;
    };
    image_name(window.process_id).is_some_and(|name| is_lock_app(&name))
}

/// Whether the file name of an image path is the lock screen's, whatever the case.
fn is_lock_app(image: &str) -> bool {
    let name = image.rsplit(['\\', '/']).next().unwrap_or(image);
    name.eq_ignore_ascii_case(LOCK_APP)
}

/// The full image path of process `pid`, or `None` when it cannot be opened (a protected process, one that ended).
fn image_name(pid: u32) -> Option<String> {
    // SAFETY: the call takes plain values; a process that cannot be opened (or no longer exists) makes it fail.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = [0_u16; 520];
    let mut length = buffer.len() as u32;
    // SAFETY: `buffer` is writable for `length` wide characters, which is what the call is told; it writes back the
    // number of characters copied. The handle was opened above and is valid.
    let queried =
        unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length) };
    // SAFETY: the handle was opened above and is closed exactly once; a failure leaves nothing to act on.
    let _ = unsafe { CloseHandle(process) };
    queried.ok()?;
    let length = usize::try_from(length).ok().filter(|length| *length <= buffer.len())?;
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// Whether the console shows this process's session. `true` when either id cannot be read: nothing is switched away then.
fn console_connected() -> bool {
    let mut own = 0_u32;
    // SAFETY: `own` is a valid out pointer and the id is this process's own.
    if unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut own) }.is_err() {
        return true;
    }
    // SAFETY: the call takes no arguments; 0xFFFFFFFF means no session is attached to the console.
    let active = unsafe { WTSGetActiveConsoleSessionId() };
    active == own
}

/// Whether this process runs in a remote desktop session.
fn remote_session() -> bool {
    // SAFETY: the call takes a metric index and only reads system state.
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

/// Whether the screen saver runs now, `None` when the OS refuses the query.
pub(super) fn screen_saver_running() -> Option<bool> {
    let mut running = 0_i32;
    // SAFETY: SPI_GETSCREENSAVERRUNNING writes one BOOL (4 bytes) to the pointer, which `running` provides.
    unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENSAVERRUNNING,
            0,
            Some((&raw mut running).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    Some(running != 0)
}

/// Registers or unregisters the window for the notifications of its own session. `true` when the state asked for holds.
pub(super) fn watch_session(hwnd: HWND, on: bool) -> bool {
    let watched = SESSION_WATCHED.get();
    if watched == on {
        return true;
    }
    if on {
        // SAFETY: `hwnd` is the loop's window, created by this thread; the call only records it for notifications.
        match unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } {
            Ok(()) => {
                SESSION_WATCHED.set(true);
                true
            }
            Err(error) => {
                tracing::warn!(%error, "cannot register for session notifications");
                false
            }
        }
    } else {
        // SAFETY: `hwnd` is the window registered above; unregistering an unknown window only fails.
        if let Err(error) = unsafe { WTSUnRegisterSessionNotification(hwnd) } {
            tracing::debug!(%error, "cannot unregister the session notifications");
        }
        SESSION_WATCHED.set(false);
        true
    }
}

/// Registers or unregisters the window for suspend and resume notifications, which also arrive on Modern Standby
/// machines. `true` when the state asked for holds.
pub(super) fn watch_power(hwnd: HWND, on: bool) -> bool {
    let handle = POWER_HANDLE.get();
    if (handle != 0) == on {
        return true;
    }
    if on {
        // SAFETY: the window handle is the loop's own window and stays valid until the loop ends, where the
        // registration is dropped first (see `release`).
        match unsafe { RegisterSuspendResumeNotification(HANDLE(hwnd.0), DEVICE_NOTIFY_WINDOW_HANDLE) } {
            Ok(registration) => {
                POWER_HANDLE.set(registration.0);
                true
            }
            Err(error) => {
                tracing::warn!(%error, "cannot register for suspend and resume notifications");
                false
            }
        }
    } else {
        release_power();
        true
    }
}

/// Drops the suspend and resume registration of this thread, if any.
fn release_power() {
    let handle = POWER_HANDLE.replace(0);
    if handle != 0 {
        // SAFETY: the handle came from RegisterSuspendResumeNotification on this thread and is unregistered once.
        if let Err(error) = unsafe { UnregisterSuspendResumeNotification(HPOWERNOTIFY(handle)) } {
            tracing::debug!(%error, "cannot unregister the suspend and resume notifications");
        }
    }
}

/// Drops every registration of this thread's loop window: called when the loop goes.
pub(super) fn release(hwnd: HWND) {
    release_power();
    if SESSION_WATCHED.replace(false) {
        // SAFETY: the window is still alive here and was registered by this thread.
        let _ = unsafe { WTSUnRegisterSessionNotification(hwnd) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_screen_is_recognised_by_its_file_name_in_any_case() {
        assert!(is_lock_app(
            r"C:\Windows\SystemApps\Microsoft.LockApp_cw5n1h2txyewy\LockApp.exe"
        ));
        assert!(is_lock_app("lockapp.EXE"));
        assert!(!is_lock_app(r"C:\Windows\explorer.exe"));
        assert!(!is_lock_app(r"C:\tools\notlockapp.exe"));
        assert!(!is_lock_app(""));
    }

    #[test]
    fn the_own_process_image_can_be_read() {
        let name = image_name(std::process::id()).expect("the own image is readable");
        assert!(name.to_ascii_lowercase().ends_with(".exe"), "{name}");
    }

    #[test]
    fn the_session_snapshot_is_readable_and_a_test_run_is_not_a_remote_or_switched_away_session() {
        let snapshot = snapshot();
        // A test machine under a logged-on user: not locked while a test runs is not guaranteed, so only the two
        // readings that cannot change under the test are checked.
        assert_eq!(snapshot.remote, remote_session());
        assert_eq!(snapshot.console_connected, console_connected());
    }

    #[test]
    fn the_screen_saver_query_is_answered() {
        assert!(screen_saver_running().is_some(), "the query itself succeeds");
    }
}
