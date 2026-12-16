//! Runs the elevated helper `sucrose-elevate.exe` beside the running executable through the shell's `runas` verb, so Windows
//! shows its own UAC prompt (D-36, D-054).
//! Sucrose never elevates itself otherwise (D-15). The command line is `--elevated <verb>` built from the closed set of
//! [`ElevatedVerb`]; nothing the caller or a client sent reaches it (T-05-17).

use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};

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

use crate::{ELEVATE_EXE, ElevateError, ElevatedVerb, userinit::elevate_result};

/// NUL-terminated UTF-16 of `text`.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The helper executable beside `running` (the running executable).
pub(crate) fn helper_beside(running: &Path) -> PathBuf {
    running.with_file_name(ELEVATE_EXE)
}

/// The helper beside `running` when that file exists; a tree without it is an error that names it, found before any
/// prompt opens.
pub(crate) fn existing_helper(running: &Path) -> Result<PathBuf, ElevateError> {
    let helper = helper_beside(running);
    if helper.is_file() {
        return Ok(helper);
    }
    let folder = running.parent().unwrap_or(running);
    Err(ElevateError::Failed(format!(
        "{ELEVATE_EXE} is missing beside {}",
        folder.display()
    )))
}

/// See [`crate::Platform::run_elevated`].
pub(crate) fn run_elevated(verb: ElevatedVerb) -> Result<(), ElevateError> {
    let running = std::env::current_exe()
        .map_err(|error| ElevateError::Failed(format!("the path of the executable is unknown: {error}")))?;
    run_elevated_at(&existing_helper(&running)?, verb)
}

/// Checks that `helper` is the elevated helper program: a file named [`ELEVATE_EXE`] that exists, so a path of anything else is an
/// error found before any prompt opens.
fn checked_helper(helper: &Path) -> Result<(), ElevateError> {
    let named = helper
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(ELEVATE_EXE));
    if !named {
        return Err(ElevateError::Failed(format!(
            "{} is not {ELEVATE_EXE}",
            helper.display()
        )));
    }
    if !helper.is_file() {
        return Err(ElevateError::Failed(format!("{} is missing", helper.display())));
    }
    Ok(())
}

/// See [`crate::run_elevated_at`]: [`run_elevated`] with the helper the caller names (the setup names the one of the App folder
/// it just installed); the command line is still `--elevated <verb>` and nothing else.
pub(crate) fn run_elevated_at(helper: &Path, verb: ElevatedVerb) -> Result<(), ElevateError> {
    checked_helper(helper)?;
    let exe = helper.to_path_buf();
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
        // How long the elevated process may run once it started (the prompt itself is not counted: the shell call returns after
        // the user answered it) depends on the verb; the process keeps running when the wait gives up.
        let waited = WaitForSingleObject(process, verb.wait_limit_ms());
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A scratch folder under the system temp folder that is removed when it drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-platform-elevate-{tag}-{}", std::process::id()));
            fs::create_dir_all(&path).expect("the scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_elevated_process_is_the_helper_beside_the_running_exe() {
        assert_eq!(
            helper_beside(Path::new(r"C:\X\App\sucrose.exe")),
            Path::new(r"C:\X\App\sucrose-elevate.exe")
        );
    }

    #[test]
    fn a_helper_that_is_missing_or_not_the_helper_is_refused_before_any_prompt() {
        let scratch = Scratch::new("checked");
        let missing = scratch.0.join(ELEVATE_EXE);
        match checked_helper(&missing) {
            Err(ElevateError::Failed(text)) => assert!(text.contains("missing"), "{text}"),
            other => panic!("expected a failure for a missing helper, got {other:?}"),
        }
        // Another program, even one that exists, is never started with the verb.
        let other = scratch.0.join("other.exe");
        fs::write(&other, b"").expect("the other program");
        match checked_helper(&other) {
            Err(ElevateError::Failed(text)) => assert!(text.contains(ELEVATE_EXE), "{text}"),
            other => panic!("expected a failure naming the helper, got {other:?}"),
        }
        // The real call stops at the same check: no prompt opens for a path with no helper.
        assert!(matches!(
            run_elevated_at(&missing, ElevatedVerb::UserinitReplaceLegacy),
            Err(ElevateError::Failed(_))
        ));
        fs::write(&missing, b"").expect("the empty helper");
        assert!(checked_helper(&missing).is_ok());
    }

    #[test]
    fn a_missing_helper_is_an_error_before_any_prompt() {
        let scratch = Scratch::new("missing");
        let running = scratch.0.join("sucrose.exe");
        match existing_helper(&running) {
            Err(ElevateError::Failed(text)) => assert!(text.contains(ELEVATE_EXE), "{text}"),
            other => panic!("expected a failure naming the helper, got {other:?}"),
        }
        let helper = scratch.0.join(ELEVATE_EXE);
        fs::write(&helper, b"").expect("the empty helper");
        assert_eq!(existing_helper(&running).expect("the helper exists now"), helper);
    }
}
