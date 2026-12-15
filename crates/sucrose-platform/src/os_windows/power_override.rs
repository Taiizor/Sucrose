//! The machine-wide power overrides on Windows (05-84, D-065): the registry and `powercfg.exe` side of
//! [`crate::power_override`]. What may be written, recorded and removed is decided there; this file only reads and writes.
//!
//! `powercfg /requestsoverride` keeps its entries under
//! `HKLM\SYSTEM\CurrentControlSet\Control\Power\PowerRequestOverride\Process` (one value per process name), which is where
//! [`WindowsOverrides::existing`] looks; Sucrose's own record is the key [`RECORD_KEY`] of the 64-bit view. The command is run
//! from the System32 folder of `GetSystemDirectoryW` with the arguments as separate items, no shell and no window.
//!
//! Only the elevated helper (`sucrose-elevate.exe`, D-054) constructs [`WindowsOverrides`]; no test does.

use std::{
    ffi::OsString,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use windows::{
    Win32::{
        Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS},
        System::{
            Registry::{
                KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_64KEY, RegDeleteKeyExW, RegDeleteValueW, RegEnumValueW,
                RegQueryInfoKeyW,
            },
            SystemInformation::GetSystemDirectoryW,
            Threading::CREATE_NO_WINDOW,
        },
    },
    core::{PCWSTR, PWSTR},
};

use super::{
    autostart::{Key, is_missing, read_value, wide, write_text},
    userinit::{create, open},
};
use crate::{
    power_override::{OverrideError, OverrideStore, RECORD_KEY, powercfg_arguments},
    userinit::UserinitError,
};

/// Where `powercfg /requestsoverride PROCESS` keeps its entries.
const OVERRIDE_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Power\PowerRequestOverride\Process";

/// The longest registry value name, in UTF-16 units, plus the terminator.
const MAX_VALUE_NAME: usize = 16_384;

fn failed(context: &'static str, error: UserinitError) -> OverrideError {
    match error {
        UserinitError::Registry { code, .. } => OverrideError::Failed { context, code },
        _ => OverrideError::Failed { context, code: 0 },
    }
}

fn platform_failed(context: &'static str, error: crate::PlatformError) -> OverrideError {
    match error {
        crate::PlatformError::Os { code, .. } => OverrideError::Failed { context, code },
        _ => OverrideError::Failed { context, code: 0 },
    }
}

/// `powercfg.exe` in the System32 folder `system`.
fn powercfg_in(system: &Path) -> PathBuf {
    system.join("powercfg.exe")
}

/// The System32 folder of this machine.
fn system_directory() -> Result<PathBuf, OverrideError> {
    let mut buffer = vec![0_u16; 260];
    // SAFETY: `buffer` is writable for its whole length, which the call is told.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(OverrideError::Failed {
            context: "GetSystemDirectoryW",
            code: 0,
        });
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..length])))
}

/// Runs `powercfg.exe` with `arguments` and waits for it.
fn run_powercfg(arguments: &[String]) -> Result<(), OverrideError> {
    let system = system_directory()?;
    let status = Command::new(powercfg_in(&system))
        .args(arguments)
        .current_dir(&system)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()
        .map_err(|error| OverrideError::Failed {
            context: "starting powercfg.exe",
            code: error.raw_os_error().unwrap_or(0),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(OverrideError::Failed {
            context: "powercfg.exe",
            code: status.code().unwrap_or(-1),
        })
    }
}

/// The names of the values of `key`.
fn value_names(key: &Key) -> Result<Vec<String>, OverrideError> {
    let mut names = Vec::new();
    let mut buffer = vec![0_u16; MAX_VALUE_NAME];
    let mut index = 0_u32;
    loop {
        let mut length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        // SAFETY: `buffer` is writable for `length` units, `length` is a valid in/out pointer, and no type or data is asked for.
        let status = unsafe {
            RegEnumValueW(
                key.0,
                index,
                Some(PWSTR(buffer.as_mut_ptr())),
                &raw mut length,
                None,
                None,
                None,
                None,
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            return Ok(names);
        }
        if status != ERROR_SUCCESS && status != ERROR_MORE_DATA {
            return Err(OverrideError::Failed {
                context: "RegEnumValueW",
                code: status.0.cast_signed(),
            });
        }
        if status == ERROR_SUCCESS {
            names.push(String::from_utf16_lossy(&buffer[..length as usize]));
        }
        index += 1;
    }
}

/// The registry and `powercfg.exe` behind [`OverrideStore`].
pub(crate) struct WindowsOverrides;

impl OverrideStore for WindowsOverrides {
    fn existing(&mut self, name: &str) -> Result<bool, OverrideError> {
        let Some(key) =
            open(OVERRIDE_KEY, KEY_QUERY_VALUE).map_err(|error| failed("opening the override key", error))?
        else {
            return Ok(false);
        };
        read_value(&key, name)
            .map(|value| value.is_some())
            .map_err(|error| platform_failed("reading an override", error))
    }

    fn recorded(&mut self) -> Result<Vec<String>, OverrideError> {
        let Some(key) = open(RECORD_KEY, KEY_QUERY_VALUE).map_err(|error| failed("opening the record key", error))?
        else {
            return Ok(Vec::new());
        };
        value_names(&key)
    }

    fn set_override(&mut self, name: &str, requests: &str) -> Result<(), OverrideError> {
        run_powercfg(&powercfg_arguments(name, Some(requests)))
    }

    fn clear_override(&mut self, name: &str) -> Result<(), OverrideError> {
        // An override somebody already took away is gone, which is what was asked for: powercfg is not asked to remove it.
        if !self.existing(name)? {
            return Ok(());
        }
        run_powercfg(&powercfg_arguments(name, None))
    }

    fn record(&mut self, name: &str, requests: &str) -> Result<(), OverrideError> {
        let key = create(RECORD_KEY).map_err(|error| failed("creating the record key", error))?;
        write_text(&key, name, requests).map_err(|error| platform_failed("writing a record", error))
    }

    fn unrecord(&mut self, name: &str) -> Result<(), OverrideError> {
        let Some(key) = open(RECORD_KEY, KEY_SET_VALUE).map_err(|error| failed("opening the record key", error))?
        else {
            return Ok(());
        };
        let name = wide(name);
        // SAFETY: `name` is NUL-terminated and outlives the call; `key` is open with KEY_SET_VALUE access.
        let status = unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) };
        if status != ERROR_SUCCESS && !is_missing(status) {
            return Err(OverrideError::Failed {
                context: "RegDeleteValueW",
                code: status.0.cast_signed(),
            });
        }
        Ok(())
    }

    fn remove_record_key_if_empty(&mut self) -> Result<(), OverrideError> {
        let Some(key) = open(RECORD_KEY, KEY_QUERY_VALUE).map_err(|error| failed("opening the record key", error))?
        else {
            return Ok(());
        };
        let (mut subkeys, mut values) = (0_u32, 0_u32);
        // SAFETY: only the two counts are asked for, through valid out pointers.
        let status = unsafe {
            RegQueryInfoKeyW(
                key.0,
                None,
                None,
                None,
                Some(&raw mut subkeys),
                None,
                None,
                Some(&raw mut values),
                None,
                None,
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(OverrideError::Failed {
                context: "RegQueryInfoKeyW",
                code: status.0.cast_signed(),
            });
        }
        drop(key);
        if subkeys != 0 || values != 0 {
            return Ok(());
        }
        let subkey = wide(RECORD_KEY);
        // SAFETY: `subkey` is NUL-terminated and outlives the call; the key is empty and no handle to it is open.
        let status = unsafe {
            RegDeleteKeyExW(
                windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
                PCWSTR(subkey.as_ptr()),
                KEY_WOW64_64KEY.0,
                None,
            )
        };
        if status != ERROR_SUCCESS && !is_missing(status) {
            return Err(OverrideError::Failed {
                context: "RegDeleteKeyExW",
                code: status.0.cast_signed(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powercfg_is_the_file_of_the_system_folder_given() {
        assert_eq!(
            powercfg_in(Path::new(r"C:\Windows\System32")),
            Path::new(r"C:\Windows\System32\powercfg.exe")
        );
    }

    #[test]
    fn the_system_folder_is_read_without_touching_anything() {
        let system = system_directory().expect("the system folder");
        assert!(system.is_absolute(), "{system:?}");
        assert!(system.join("kernel32.dll").is_file(), "{system:?}");
    }
}
