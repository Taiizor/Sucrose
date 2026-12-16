//! The Winlogon `Userinit` value on Windows (TRAY-04, D-36): the registry side of Priority startup. What may be written,
//! and in which order, is decided by [`crate::userinit`]; this file only reads and writes the values and says whether
//! the process holds the right to write them.
//!
//! The elevated process (`sucrose-elevate.exe`, D-054) is the only writer. Everything is read from the 64-bit registry view, so a 32-bit build changes
//! the value Windows reads.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HANDLE},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Registry::{
                HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, KEY_WOW64_64KEY, REG_OPTION_NON_VOLATILE,
                REG_SAM_FLAGS, REG_SZ, RegCreateKeyExW, RegDeleteKeyExW, RegOpenKeyExW, RegQueryInfoKeyW,
            },
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
    core::{HRESULT, PCWSTR},
};

use super::{
    autostart::{Key, is_missing, read_value, wide, write_text},
    power_override::WindowsOverrides,
};
use crate::{
    AutostartState, ElevatedVerb, PlatformError,
    power_override::{add_recorded, remove_recorded},
    userinit::{
        MachineKeyStore, UserinitError, UserinitStore, decode_reg_sz, has_token, iso_utc, run_verb_with, token_exists,
        uninstall_machine_with,
    },
};

/// The key that holds the value Windows starts at sign-in.
const WINLOGON_KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
/// The value of that key: a comma-separated list of programs, the first of which is `userinit.exe`.
const USERINIT_VALUE: &str = "Userinit";
/// Where the value before a change is saved (values `Userinit` and `Saved`).
pub(super) const BACKUP_KEY: &str = r"Software\Sucrose\UserinitBackup";
/// The machine-wide key of Sucrose that holds the backup and the power override records.
const SUCROSE_KEY: &str = r"Software\Sucrose";
/// The backup's value that holds the time it was saved.
const SAVED_VALUE: &str = "Saved";

fn registry(context: &'static str, error: PlatformError) -> UserinitError {
    match error {
        PlatformError::Os { code, .. } => UserinitError::Registry { context, code },
        _ => UserinitError::Registry { context, code: 0 },
    }
}

fn status_error(context: &'static str, status: windows::Win32::Foundation::WIN32_ERROR) -> UserinitError {
    UserinitError::Registry {
        context,
        code: HRESULT::from_win32(status.0).0,
    }
}

/// Opens the HKLM key `subkey` in the 64-bit view; `None` when it does not exist.
pub(super) fn open(subkey: &str, access: REG_SAM_FLAGS) -> Result<Option<Key>, UserinitError> {
    let subkey = wide(subkey);
    let mut handle = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated and outlives the call; `handle` is a valid out pointer.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            None,
            access | KEY_WOW64_64KEY,
            &raw mut handle,
        )
    };
    if is_missing(status) {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(status_error("RegOpenKeyExW", status));
    }
    Ok(Some(Key(handle)))
}

/// Opens the HKLM key `subkey` in the 64-bit view for writing, creating it when it is missing.
pub(super) fn create(subkey: &str) -> Result<Key, UserinitError> {
    let subkey = wide(subkey);
    let mut handle = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated and outlives the call; no class, security attributes or disposition are requested
    // and `handle` is a valid out pointer.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY,
            None,
            &raw mut handle,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(status_error("RegCreateKeyExW", status));
    }
    Ok(Key(handle))
}

/// The text of the Userinit value; a value that is missing, is not a REG_SZ, or whose data is not well-formed text
/// ([`decode_reg_sz`]: nothing is replaced or cut to make it fit) is [`UserinitError::NotPlainString`].
fn read_userinit() -> Result<String, UserinitError> {
    let Some(key) = open(WINLOGON_KEY, KEY_QUERY_VALUE)? else {
        return Err(UserinitError::NotPlainString);
    };
    match read_value(&key, USERINIT_VALUE).map_err(|error| registry("reading Userinit", error))? {
        Some((kind, bytes)) if kind == REG_SZ => decode_reg_sz(&bytes),
        _ => Err(UserinitError::NotPlainString),
    }
}

/// See [`crate::userinit::current_value`].
pub(crate) fn userinit_value() -> Result<String, UserinitError> {
    read_userinit()
}

/// See [`crate::Platform::userinit_state`]: read without elevation, a value that cannot be read is absent.
pub(crate) fn userinit_state(exe: &Path) -> AutostartState {
    let present = exe
        .to_str()
        .is_some_and(|ours| read_userinit().is_ok_and(|value| has_token(&value, ours)));
    AutostartState {
        entry_present: present,
        ..AutostartState::default()
    }
}

/// See [`crate::Platform::userinit_exists`]: the same read, with a read that failed kept apart from a token that is not
/// there. A path that is not text cannot be a token.
pub(crate) fn userinit_exists(exe: &Path) -> Result<bool, PlatformError> {
    let Some(ours) = exe.to_str() else {
        return Ok(false);
    };
    token_exists(read_userinit(), ours).map_err(|error| match error {
        UserinitError::Registry { context, code } => PlatformError::Os { context, code },
        other => PlatformError::Failed {
            context: "reading Userinit",
            message: other.to_string(),
        },
    })
}

/// The registry behind [`UserinitStore`].
struct RegistryStore;

impl UserinitStore for RegistryStore {
    fn read(&mut self) -> Result<String, UserinitError> {
        read_userinit()
    }

    fn write_backup(&mut self, original: &str) -> Result<(), UserinitError> {
        let key = create(BACKUP_KEY)?;
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        write_text(&key, USERINIT_VALUE, original).map_err(|error| registry("saving the Userinit backup", error))?;
        write_text(&key, SAVED_VALUE, &iso_utc(secs)).map_err(|error| registry("saving the Userinit backup", error))
    }

    fn write(&mut self, value: &str) -> Result<(), UserinitError> {
        let Some(key) = open(WINLOGON_KEY, KEY_SET_VALUE)? else {
            return Err(UserinitError::NotPlainString);
        };
        write_text(&key, USERINIT_VALUE, value).map_err(|error| registry("writing Userinit", error))
    }
}

/// Deletes the HKLM key `subkey` (64-bit view); a key that is not there is success. With `only_if_empty` it is deleted only when it
/// holds no value and no subkey. A key with subkeys is never deleted by this call (the OS refuses it).
fn delete_key(subkey: &str, only_if_empty: bool) -> Result<(), UserinitError> {
    if only_if_empty {
        let Some(key) = open(subkey, KEY_QUERY_VALUE)? else {
            return Ok(());
        };
        let (mut subkeys, mut values) = (0_u32, 0_u32);
        // SAFETY: only the two counts are asked for, through valid out pointers; `key` is open with KEY_QUERY_VALUE access.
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
            return Err(status_error("RegQueryInfoKeyW", status));
        }
        drop(key);
        if subkeys != 0 || values != 0 {
            return Ok(());
        }
    }
    let name = wide(subkey);
    // SAFETY: `name` is NUL-terminated and outlives the call; no handle to the key is open here.
    let status = unsafe { RegDeleteKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(name.as_ptr()), KEY_WOW64_64KEY.0, None) };
    if status != ERROR_SUCCESS && !is_missing(status) {
        return Err(status_error("RegDeleteKeyExW", status));
    }
    Ok(())
}

/// The two machine keys of Sucrose behind [`MachineKeyStore`].
struct RegistryKeys;

impl MachineKeyStore for RegistryKeys {
    fn delete_backup(&mut self) -> Result<(), UserinitError> {
        delete_key(BACKUP_KEY, false)
    }

    fn delete_root_if_empty(&mut self) -> Result<(), UserinitError> {
        delete_key(SUCROSE_KEY, true)
    }
}

/// Whether this process runs with an elevated token. A token that cannot be read counts as not elevated.
pub(crate) fn is_elevated() -> bool {
    let mut handle = HANDLE::default();
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing, and `handle` is a valid out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) }.is_err() {
        return false;
    }
    let token = super::Token(handle);
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0_u32;
    // SAFETY: `elevation` is a TOKEN_ELEVATION of the size passed, `returned` is a valid out pointer, and the token
    // handle stays open until `token` is dropped at the end of the function.
    let read = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &raw mut returned,
        )
    };
    read.is_ok() && elevation.TokenIsElevated != 0
}

/// Sucrose's own Userinit token for the helper `helper`: `sucrose.exe` in the helper's own folder, byte for byte the path the
/// service compares in [`userinit_state`] (D-053, D-054).
pub(crate) fn service_exe_beside(helper: &Path) -> PathBuf {
    helper.with_file_name("sucrose.exe")
}

/// See [`crate::run_verb`]: the elevated process's work on the real registry. The token is `sucrose.exe` beside the helper.
pub(crate) fn run_verb(verb: ElevatedVerb) -> u8 {
    match verb {
        ElevatedVerb::UserinitAdd | ElevatedVerb::UserinitRemove | ElevatedVerb::UserinitReplaceLegacy => {
            let Ok(helper) = std::env::current_exe() else {
                return crate::userinit::EXIT_REFUSED;
            };
            run_verb_with(verb, is_elevated(), &service_exe_beside(&helper), &mut RegistryStore)
        }
        // The power overrides take no path at all: the names are constants of the pure plan.
        ElevatedVerb::PowerOverrideAdd => add_recorded(is_elevated(), &mut WindowsOverrides),
        ElevatedVerb::PowerOverrideRemove => remove_recorded(is_elevated(), &mut WindowsOverrides),
        // The lock screen: the helper's own folder and the pipe are the only inputs (D-069).
        ElevatedVerb::LockApply | ElevatedVerb::LockRemove | ElevatedVerb::LockRefresh => {
            let Ok(helper) = std::env::current_exe() else {
                return crate::userinit::EXIT_REFUSED;
            };
            let mut machine = super::lock_screen::WindowsLockMachine::new();
            let elevated = is_elevated();
            match verb {
                ElevatedVerb::LockApply => crate::lock_screen::apply_with(elevated, &helper, &mut machine),
                ElevatedVerb::LockRefresh => crate::lock_screen::refresh_with(elevated, &helper, &mut machine),
                _ => crate::lock_screen::remove_with(elevated, &mut machine),
            }
        }
        // The uninstaller's step: the token is `sucrose.exe` beside the helper, the overrides and keys are constants.
        ElevatedVerb::UninstallMachine => {
            let Ok(helper) = std::env::current_exe() else {
                return crate::userinit::EXIT_REFUSED;
            };
            uninstall_machine_with(
                is_elevated(),
                &service_exe_beside(&helper),
                &mut RegistryStore,
                &mut WindowsOverrides,
                &mut RegistryKeys,
                &mut super::lock_screen::WindowsLockMachine::new(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_is_the_service_beside_the_helper() {
        assert_eq!(
            service_exe_beside(Path::new(r"C:\X\App\sucrose-elevate.exe")),
            Path::new(r"C:\X\App\sucrose.exe")
        );
    }
}
