//! Opens an address in the default browser through the shell (T-05-12): the one caller passes a fixed https address.

use std::os::windows::ffi::OsStrExt;

use windows::{
    Win32::UI::{
        Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
    core::PCWSTR,
};

use crate::{PlatformError, is_https_url};

/// NUL-terminated UTF-16 of `text`.
fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// See [`crate::Platform::open_url`].
pub(crate) fn open_url(url: &str) -> Result<(), PlatformError> {
    if !is_https_url(url) {
        return Err(PlatformError::Failed {
            context: "opening an address",
            message: "only https addresses are opened".to_owned(),
        });
    }
    let verb = wide("open");
    let file = wide(url);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..SHELLEXECUTEINFOW::default()
    };
    // SAFETY: `info` is fully initialised and its two strings are NUL-terminated and outlive the call; no mask asks for a
    // process handle, so nothing is left to close.
    unsafe { ShellExecuteExW(&raw mut info) }.map_err(|error| PlatformError::Os {
        context: "opening an address",
        code: error.code().0,
    })
}
