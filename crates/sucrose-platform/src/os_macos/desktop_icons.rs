//! Hide desktop icons on macOS (D-23, D-42): Finder draws them, and its preference `CreateDesktop` is what turns them off.
//! A running Finder does not look at the preference again, so a change ends Finder and macOS starts a new one, which closes
//! Finder's open windows. Writing another application's preference needs no permission from a process without a sandbox.

use std::{
    io,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{
    CFBoolean, CFNumber, CFPreferencesAppSynchronize, CFPreferencesCopyAppValue, CFPreferencesSetAppValue, CFString,
    CFType,
};
use objc2_foundation::NSString;

use crate::{
    IconsSetting, PlatformError,
    icons_mac::{self, PreferenceValue},
};

/// Finder's bundle identifier, which is also the domain of its preferences.
const FINDER: &str = "com.apple.finder";

/// The preference that makes Finder draw the desktop.
const KEY: &str = "CreateDesktop";

/// How long a new Finder process is waited for after the old one was asked to end. The probe saw one within 2 s
/// (06-PROBE.md, `b_finder_restart`).
const RESTART_WAIT: Duration = Duration::from_secs(10);

/// How long a new Finder process is waited for after Sucrose started Finder itself.
const START_WAIT: Duration = Duration::from_secs(5);

/// How often the running applications are asked for while waiting.
const POLL: Duration = Duration::from_millis(100);

/// What Finder's preference says now.
pub(super) fn setting() -> IconsSetting {
    let application = CFString::from_static_str(FINDER);
    // Takes over what another process wrote since this one last read the domain.
    CFPreferencesAppSynchronize(&application);
    let value = CFPreferencesCopyAppValue(&CFString::from_static_str(KEY), &application);
    icons_mac::setting_of(value.as_deref().map(preference_value))
}

/// A property list value as [`icons_mac`] reads it.
pub(super) fn preference_value(value: &CFType) -> PreferenceValue {
    if let Some(flag) = value.downcast_ref::<CFBoolean>() {
        PreferenceValue::Bool(flag.as_bool())
    } else if let Some(number) = value.downcast_ref::<CFNumber>() {
        number.as_f64().map_or(PreferenceValue::Other, PreferenceValue::Number)
    } else if let Some(text) = value.downcast_ref::<CFString>() {
        PreferenceValue::Text(text.to_string())
    } else {
        PreferenceValue::Other
    }
}

/// Writes `setting` into Finder's preferences ([`IconsSetting::Default`] removes the key), reads it back, and with
/// `restart` restarts Finder so that it takes effect.
///
/// A call with `restart` waits for seconds and **must run on a worker thread**: which applications run changes only while
/// the main run loop turns, so on the main thread the wait would never see the new Finder.
///
/// # Errors
/// [`PlatformError::Failed`] when the preference does not hold the value afterwards, when Finder is not running (the
/// preference is written and nothing on the screen changes) or when no new Finder came back.
pub(super) fn write(setting: IconsSetting, restart: bool) -> Result<(), PlatformError> {
    let application = CFString::from_static_str(FINDER);
    let value: Option<&CFType> = match setting {
        IconsSetting::Default => None,
        IconsSetting::Shown => Some(CFBoolean::new(true)),
        IconsSetting::Hidden => Some(CFBoolean::new(false)),
    };
    // SAFETY: the value is a CFBoolean, a property list type, or none, which removes the key; the call retains what it
    // keeps, and both strings live for the whole call.
    unsafe { CFPreferencesSetAppValue(&CFString::from_static_str(KEY), value, &application) };
    if !CFPreferencesAppSynchronize(&application) {
        return Err(failed("Finder's preference could not be saved".to_owned()));
    }
    let read = self::setting();
    if read != setting {
        return Err(failed(format!(
            "Finder's preference reads {read:?} after {setting:?} was written"
        )));
    }
    if restart {
        restart_finder()?;
    }
    Ok(())
}

fn failed(message: String) -> PlatformError {
    PlatformError::Failed {
        context: "desktop icons",
        message,
    }
}

/// Ends the user's Finder and waits for the next one, starting it when macOS does not.
fn restart_finder() -> Result<(), PlatformError> {
    let Some(old) = finder_pid() else {
        // A file manager in Finder's place is left alone: there is nothing to restart.
        return Err(failed("Finder is not running, only its preference changed".to_owned()));
    };
    // SAFETY: kill sends a signal and touches no memory of this process. The pid is above 0, so it names one process:
    // Finder's, read just now and checked to be the user's own.
    if unsafe { libc::kill(old, libc::SIGTERM) } != 0 {
        let error = io::Error::last_os_error();
        // No such process: it ended by itself meanwhile, and the next one reads the preference.
        if error.raw_os_error() != Some(libc::ESRCH) {
            return Err(PlatformError::Os {
                context: "ending Finder",
                code: error.raw_os_error().unwrap_or_default(),
            });
        }
    }
    if new_finder_within(old, RESTART_WAIT) {
        return Ok(());
    }
    tracing::warn!("Finder did not come back by itself, starting it");
    let started = Command::new("/usr/bin/open")
        .args(["-b", FINDER])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match started {
        Ok(status) if status.success() => {}
        Ok(status) => tracing::warn!(%status, "Finder could not be started"),
        Err(error) => tracing::warn!(%error, "Finder could not be started"),
    }
    if new_finder_within(old, START_WAIT) {
        Ok(())
    } else {
        Err(failed("Finder did not come back".to_owned()))
    }
}

/// Whether a Finder other than `old` runs before `wait` is over.
fn new_finder_within(old: libc::pid_t, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    loop {
        if finder_pid().is_some_and(|pid| pid != old) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(POLL);
    }
}

/// The process id of the user's own Finder, found by its bundle identifier, never by a process name.
fn finder_pid() -> Option<libc::pid_t> {
    // A worker thread has no autorelease pool of its own, so each look has one and keeps only the number.
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(FINDER))
            .to_vec()
            .iter()
            .map(|application| application.processIdentifier())
            .find(|&pid| pid > 0 && is_own_process(pid))
    })
}

/// Whether the process runs under the uid of this one.
fn is_own_process(pid: libc::pid_t) -> bool {
    // SAFETY: proc_bsdinfo holds integers and character arrays only, for which all zero bytes are a valid value.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: the buffer is `info`, exactly `size` bytes that the call may write and that live for the whole call.
    let written = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    written == size && info.pbi_uid == crate::current_uid()
}
