//! The small OS services of macOS: the language of the user (`CFLocaleCopyPreferredLanguages`), web addresses and the
//! one System Settings pane through NSWorkspace, the home folder, the model of the Mac and the clock every process
//! reads alike. None of them needs the main thread or a permission.

use std::{
    ffi::{CStr, OsString, c_char},
    mem::{self, MaybeUninit},
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    ptr,
};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CFLocale, CFString};
use objc2_foundation::{NSString, NSURL};

use crate::{DeviceNames, PlatformError, SettingsPane, current_uid, is_https_url, open_first};

/// The most characters of the model that are kept, as on Windows.
const MODEL_CHARS: usize = 250;

/// The largest buffer the user's passwd entry is read into.
const PASSWD_BUFFER_LIMIT: usize = 1 << 20;

/// The first language of the user's list in System Settings, as macOS names it (`tr-TR`, `zh-Hans-CN`). Any thread.
pub(super) fn os_ui_language() -> Option<String> {
    let languages = CFLocale::preferred_languages()?;
    // SAFETY: CFLocaleCopyPreferredLanguages documents an array of CFString, and nothing changes the array.
    let languages = unsafe { languages.cast_unchecked::<CFString>() };
    let first = languages.get(0)?.to_string();
    (!first.is_empty()).then_some(first)
}

/// Hands `address` to NSWorkspace, which opens it with the application registered for it; `false` when macOS refuses it
/// or it is no URL. Any thread. Only fixed addresses and https addresses that passed [`is_https_url`] come here.
fn open(address: &str) -> bool {
    autoreleasepool(|_| {
        NSURL::URLWithString(&NSString::from_str(address))
            .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
    })
}

/// Opens an https address in the default browser. Anything else is refused before macOS is asked (T-06-40).
pub(super) fn open_url(url: &str) -> Result<(), PlatformError> {
    let failed = |message: &str| PlatformError::Failed {
        context: "opening an address",
        message: message.to_owned(),
    };
    if !is_https_url(url) {
        return Err(failed("only an https address is opened"));
    }
    if open(url) {
        Ok(())
    } else {
        Err(failed("macOS refused to open the address"))
    }
}

/// Opens the pane of System Settings, and System Settings itself when macOS refuses the pane's address.
pub(super) fn open_settings_pane(pane: SettingsPane) -> Result<(), PlatformError> {
    match open_first(&pane.targets(), open) {
        Some(target) => {
            if target != pane.url() {
                tracing::warn!(
                    ?pane,
                    "macOS refused the address of the settings pane, System Settings was opened instead"
                );
            }
            Ok(())
        }
        None => Err(PlatformError::Failed {
            context: "opening the system settings",
            message: "macOS refused the pane and System Settings".to_owned(),
        }),
    }
}

/// The model identifier of this Mac (`hw.model`, for example `Mac15,3`) and its maker. The identifier names a kind of
/// Mac, not this one.
pub(crate) fn device_names() -> DeviceNames {
    DeviceNames {
        model: hardware_model(),
        manufacturer: Some("Apple Inc.".to_owned()),
    }
}

fn hardware_model() -> Option<String> {
    let mut buffer = [0_u8; 256];
    let mut length = buffer.len();
    // SAFETY: the name is NUL-terminated, `buffer` is writable for `length` bytes and the call writes no more than
    // that; no new value is passed, so nothing is changed.
    let status = unsafe {
        libc::sysctlbyname(
            c"hw.model".as_ptr(),
            buffer.as_mut_ptr().cast(),
            &raw mut length,
            ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let value = buffer.get(..length)?;
    let value = CStr::from_bytes_until_nul(value).ok()?.to_string_lossy();
    let model: String = value.trim().chars().take(MODEL_CHARS).collect();
    (!model.is_empty()).then_some(model)
}

/// The home folder of the user: the one of the passwd entry, else an absolute `HOME` of the session.
pub(super) fn home_folder() -> Option<PathBuf> {
    passwd_home().or_else(|| {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
    })
}

fn passwd_home() -> Option<PathBuf> {
    let mut buffer: Vec<c_char> = vec![0; 1024];
    loop {
        let mut entry = MaybeUninit::<libc::passwd>::uninit();
        let mut found: *mut libc::passwd = ptr::null_mut();
        // SAFETY: `entry` and `found` are writable, and `buffer` is writable for the length passed with it; the call
        // keeps none of them.
        let status = unsafe {
            libc::getpwuid_r(
                current_uid(),
                entry.as_mut_ptr(),
                buffer.as_mut_ptr(),
                buffer.len(),
                &raw mut found,
            )
        };
        if status == libc::ERANGE && buffer.len() < PASSWD_BUFFER_LIMIT {
            let length = buffer.len() * 2;
            buffer.resize(length, 0);
            continue;
        }
        if status != 0 || found.is_null() {
            return None;
        }
        // SAFETY: a successful call with a result has filled `entry`, and `found` points to it.
        let entry = unsafe { entry.assume_init() };
        if entry.pw_dir.is_null() {
            return None;
        }
        // SAFETY: `pw_dir` is a NUL-terminated string inside `buffer`, which is alive and unchanged here.
        let folder = unsafe { CStr::from_ptr(entry.pw_dir) };
        let folder = PathBuf::from(OsString::from_vec(folder.to_bytes().to_vec()));
        return folder.is_absolute().then_some(folder);
    }
}

/// `CLOCK_MONOTONIC_RAW` in nanoseconds: one clock for every process of the Mac, which no change or adjustment of the
/// wall clock moves.
pub(crate) fn monotonic_ns() -> u64 {
    // SAFETY: `timespec` is a C struct of integers, for which all zero bytes are a value.
    let mut time: libc::timespec = unsafe { mem::zeroed() };
    // SAFETY: `time` is a writable timespec, the only thing the call writes.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_RAW, &raw mut time) };
    if status != 0 {
        return 0;
    }
    let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
    let nanoseconds = u64::try_from(time.tv_nsec).unwrap_or(0);
    seconds.saturating_mul(1_000_000_000).saturating_add(nanoseconds)
}
