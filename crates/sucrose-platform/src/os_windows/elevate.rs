//! Runs Sucrose's own executable elevated through the shell's `runas` verb, so Windows shows its own UAC prompt (D-36).
//! Sucrose never elevates itself otherwise (D-15). The command line is `--elevated <verb>` built from the closed set of
//! [`ElevatedVerb`]; nothing the caller or a client sent reaches it (T-05-17).

use std::os::windows::ffi::OsStrExt;

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0},
        System::Threading::{GetExitCodeProcess, WaitForSingleObject},
        UI::{
            Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::{HRESULT, PCWSTR},
};

use crate::{ElevateError, ElevatedVerb, userinit::elevate_result};

/// How long the elevated process may run once it started (the prompt itself is not counted: the shell call returns
/// after the user answered it). The process keeps running when the wait gives up.
const WAIT_LIMIT_MS: u32 = 60 * 1000;

/// NUL-terminated UTF-16 of `text`.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// See [`crate::Platform::run_elevated`].
pub(crate) fn run_elevated(verb: ElevatedVerb) -> Result<(), ElevateError> {
    let exe = std::env::current_exe()
        .map_err(|error| ElevateError::Failed(format!("the path of the executable is unknown: {error}")))?;
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let action = wide("runas");
    let parameters = wide(&format!("--elevated {}", verb.as_arg()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(action.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..SHELLEXECUTEINFOW::default()
    };
    // SAFETY: `info` is fully initialised and its three strings are NUL-terminated and outlive the call; with
    // SEE_MASK_NOCLOSEPROCESS a successful call leaves a process handle in `hProcess` that is closed below.
    if let Err(error) = unsafe { ShellExecuteExW(&raw mut info) } {
        // A refused prompt is an error of the shell call, ERROR_CANCELLED as an HRESULT.
        return Err(if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            ElevateError::UacRefused
        } else {
            ElevateError::Failed(format!(
                "starting the elevated process failed with OS error {}",
                error.code().0
            ))
        });
    }
    let process = info.hProcess;
    if process.is_invalid() {
        return Err(ElevateError::Failed(
            "the shell returned no process to wait for".to_owned(),
        ));
    }
    // SAFETY: `process` is the valid handle ShellExecuteExW returned and is closed exactly once, after the wait and the
    // exit code are read.
    unsafe {
        let waited = WaitForSingleObject(process, WAIT_LIMIT_MS);
        let result = if waited == WAIT_OBJECT_0 {
            let mut code = 0_u32;
            match GetExitCodeProcess(process, &raw mut code) {
                Ok(()) => elevate_result(code),
                Err(error) => Err(ElevateError::Failed(format!(
                    "reading the exit code failed with OS error {}",
                    error.code().0
                ))),
            }
        } else {
            Err(ElevateError::Failed(
                "the elevated process did not finish in time".to_owned(),
            ))
        };
        let _ = CloseHandle(process);
        result
    }
}
