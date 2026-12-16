//! The folders and files of the DLL: everything lives in the folder the DLL itself was loaded from (`%ProgramFiles%\Sucrose\LockScreen`
//! once installed, D-069), so a copy of the DLL anywhere else reads and writes nothing of the installed one. The folders
//! are made by the elevated helper, never by the DLL (D-17).

use std::path::PathBuf;

use sucrose_core::lock_screen::{
    CACHE_FOLDER, CONFIG_FILE, GUARD_FILE, LOG_FILE, LOGS_FOLDER, MEDIA_FOLDER, STATUS_FILE,
};
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows::core::{PCWSTR, Result};

/// The path of this DLL (the module that contains this function).
fn own_module_path() -> Result<PathBuf> {
    let mut module = HMODULE::default();
    // SAFETY: FROM_ADDRESS makes the second argument an address inside the module; UNCHANGED_REFCOUNT means no handle to
    // release; `module` is a valid out pointer.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(own_module_path as *const () as *const u16),
            &mut module,
        )?;
    }
    let mut buffer = vec![0u16; 2048];
    // SAFETY: the buffer is valid for writes of its whole length; the call returns the number of units written.
    let length = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(E_FAIL.into());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

/// The folder of the DLL; `None` when the system cannot say.
#[must_use]
pub fn own_folder() -> Option<PathBuf> {
    own_module_path().ok()?.parent().map(PathBuf::from)
}

fn under(parts: &[&str]) -> Option<PathBuf> {
    let mut path = own_folder()?;
    path.extend(parts);
    Some(path)
}

/// The config the elevated helper wrote.
#[must_use]
pub fn config_file() -> Option<PathBuf> {
    under(&[CONFIG_FILE])
}

/// The status file the DLL writes after a lock.
#[must_use]
pub fn status_file() -> Option<PathBuf> {
    under(&[STATUS_FILE])
}

/// The crash guard file.
#[must_use]
pub fn guard_file() -> Option<PathBuf> {
    under(&[GUARD_FILE])
}

/// The folder of the protected medium copy.
#[must_use]
pub fn media_folder() -> Option<PathBuf> {
    under(&[MEDIA_FOLDER])
}

/// The folder of the decoded first frames.
#[must_use]
pub fn cache_folder() -> Option<PathBuf> {
    under(&[CACHE_FOLDER])
}

/// The log file the DLL appends to.
#[must_use]
pub fn log_file() -> Option<PathBuf> {
    under(&[LOGS_FOLDER, LOG_FILE])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_lies_inside_the_folder_of_the_dll() {
        let own = own_folder().expect("the test executable's folder");
        assert!(own.is_dir(), "{}", own.display());
        for (path, tail) in [
            (config_file(), "Config.json"),
            (status_file(), "Status.json"),
            (guard_file(), "Guard.json"),
            (media_folder(), "Media"),
            (cache_folder(), "Cache"),
            (log_file(), "Logs\\LockScreen.log"),
        ] {
            let path = path.expect("a path");
            assert_eq!(path, own.join(tail), "{tail}");
            assert!(path.starts_with(&own));
        }
    }
}
