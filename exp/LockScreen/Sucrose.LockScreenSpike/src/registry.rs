//! The registry keys of the credential provider and a few read and delete helpers (HKLM, 64-bit view).
//!
//! Registration writes exactly two keys, the same layout the legacy provider used (docs/legacy/lock-screen.md 4.1):
//! `HKLM\SOFTWARE\Classes\CLSID\{CLSID}` with `InprocServer32` (default = the DLL path, `ThreadingModel` = `Apartment`)
//! and `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{CLSID}`. Unregistration deletes
//! exactly those two. Nothing here runs from a test: only the elevated installer and the `DllRegisterServer` entry call
//! the writers.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_EXPAND_SZ,
    RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
};
use windows::core::{Error, HSTRING, Result};

use crate::{SPIKE_CLSID_TEXT, SPIKE_NAME};

/// The class registration key of a CLSID (a braced string).
#[must_use]
pub fn class_key(clsid_text: &str) -> String {
    format!("SOFTWARE\\Classes\\CLSID\\{clsid_text}")
}

/// The InprocServer32 key of a CLSID.
#[must_use]
pub fn inproc_key(clsid_text: &str) -> String {
    format!("{}\\InprocServer32", class_key(clsid_text))
}

/// The credential provider list key of a CLSID.
#[must_use]
pub fn provider_key(clsid_text: &str) -> String {
    format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\Credential Providers\\{clsid_text}")
}

/// Wide string with a terminating NUL, as bytes for REG_SZ.
fn reg_sz_bytes(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn check(code: WIN32_ERROR) -> Result<()> {
    if code.0 == 0 {
        Ok(())
    } else {
        Err(Error::from(code.to_hresult()))
    }
}

/// Creates `subkey` under HKLM (if needed) and sets one string value (`name` empty = the default value).
fn set_string(subkey: &str, name: &str, value: &str) -> Result<()> {
    let mut key = HKEY::default();
    // SAFETY: `key` is a valid out pointer; the strings outlive the calls; the key handle is closed below on every path.
    unsafe {
        check(RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(subkey),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE | KEY_WOW64_64KEY,
            None,
            &mut key,
            None,
        ))?;
        let result = check(RegSetValueExW(
            key,
            &HSTRING::from(name),
            None,
            REG_SZ,
            Some(&reg_sz_bytes(value)),
        ));
        let _ = RegCloseKey(key);
        result
    }
}

/// Reads a string value of HKLM (`name` empty = the default value); `None` when the key or value is missing.
#[must_use]
pub fn get_string(subkey: &str, name: &str) -> Option<String> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
    let mut size: u32 = 0;
    // SAFETY: the first call only asks for the size (no data pointer); the second writes at most `size` bytes into a
    // buffer of exactly that many bytes; every pointer is valid for the call.
    unsafe {
        let probe = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(subkey),
            &HSTRING::from(name),
            flags,
            None,
            None,
            Some(&mut size),
        );
        if probe.0 != 0 && probe != ERROR_MORE_DATA || size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        let mut size_bytes = u32::try_from(buffer.len() * 2).ok()?;
        let read = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(subkey),
            &HSTRING::from(name),
            flags,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size_bytes),
        );
        if read.0 != 0 {
            return None;
        }
        let units = (size_bytes as usize / 2).min(buffer.len());
        let end = buffer[..units].iter().position(|&unit| unit == 0).unwrap_or(units);
        Some(String::from_utf16_lossy(&buffer[..end]))
    }
}

/// True when the HKLM key exists.
#[must_use]
pub fn key_exists(subkey: &str) -> bool {
    use windows::Win32::System::Registry::{KEY_READ, RegOpenKeyExW};
    let mut key = HKEY::default();
    // SAFETY: `key` is a valid out pointer and the handle is closed right away when the open succeeds.
    unsafe {
        let code = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(subkey),
            None,
            KEY_READ | KEY_WOW64_64KEY,
            &mut key,
        );
        if code.0 == 0 {
            let _ = RegCloseKey(key);
            true
        } else {
            false
        }
    }
}

/// Deletes an HKLM key with everything below it; a key that is already gone counts as success.
pub fn delete_tree(subkey: &str) -> Result<()> {
    // SAFETY: plain value arguments; the key name outlives the calls.
    unsafe {
        let tree = RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(subkey));
        if tree.0 != 0 && tree != ERROR_FILE_NOT_FOUND {
            return check(tree);
        }
        let key = RegDeleteKeyW(HKEY_LOCAL_MACHINE, &HSTRING::from(subkey));
        if key.0 != 0 && key != ERROR_FILE_NOT_FOUND {
            return check(key);
        }
    }
    Ok(())
}

/// True when `path` lies under `base`: compared without case, with either slash, refusing any `..` segment, and only on
/// a segment boundary (`C:\Program Files X` is not under `C:\Program Files`).
#[must_use]
pub fn is_under(path: &str, base: &str) -> bool {
    fn normalize(text: &str) -> String {
        let text = text.replace('/', "\\");
        let text = text.strip_prefix("\\\\?\\").unwrap_or(&text);
        text.trim_end_matches('\\').to_lowercase()
    }
    let (path, base) = (normalize(path), normalize(base));
    if base.is_empty() || path.split('\\').any(|segment| segment == "..") {
        return false;
    }
    path.len() > base.len() && path.starts_with(&base) && path.as_bytes()[base.len()] == b'\\'
}

/// Registers the spike for `dll`, which must lie under `%ProgramFiles%` (T-05-35: a user-writable location would give
/// code execution as SYSTEM). Writes exactly the two keys of the module doc.
pub fn register(dll: &Path) -> Result<()> {
    let program_files = crate::paths::program_files().ok_or_else(|| Error::from(windows::Win32::Foundation::E_FAIL))?;
    let text = dll.to_string_lossy();
    if !is_under(&text, &program_files.to_string_lossy()) {
        return Err(Error::new(
            windows::Win32::Foundation::E_ACCESSDENIED,
            "the DLL is not under %ProgramFiles%; the spike refuses to register it",
        ));
    }
    set_string(&class_key(SPIKE_CLSID_TEXT), "", SPIKE_NAME)?;
    let inproc = inproc_key(SPIKE_CLSID_TEXT);
    set_string(&inproc, "", &text)?;
    set_string(&inproc, "ThreadingModel", "Apartment")?;
    set_string(&provider_key(SPIKE_CLSID_TEXT), "", SPIKE_NAME)
}

/// Deletes exactly the two keys of the spike's CLSID.
pub fn unregister() -> Result<()> {
    delete_tree(&provider_key(SPIKE_CLSID_TEXT))?;
    delete_tree(&class_key(SPIKE_CLSID_TEXT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_names_match_the_legacy_layout() {
        let clsid = "{00000000-0000-0000-0000-000000000001}";
        assert_eq!(
            class_key(clsid),
            "SOFTWARE\\Classes\\CLSID\\{00000000-0000-0000-0000-000000000001}"
        );
        assert_eq!(inproc_key(clsid), format!("{}\\InprocServer32", class_key(clsid)));
        assert_eq!(
            provider_key(clsid),
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\Credential Providers\\{00000000-0000-0000-0000-000000000001}"
        );
    }

    #[test]
    fn a_path_is_under_program_files_only_on_a_segment_boundary_without_dotdot() {
        let pf = "C:\\Program Files";
        assert!(is_under("C:\\Program Files\\Sucrose\\LockScreenSpike\\a.dll", pf));
        assert!(is_under("c:/program files/Sucrose/a.dll", pf));
        assert!(is_under("\\\\?\\C:\\Program Files\\Sucrose\\a.dll", pf));
        assert!(
            !is_under("C:\\Program Files X\\a.dll", pf),
            "a sibling folder with the same prefix"
        );
        assert!(
            !is_under("C:\\Program Files", pf),
            "the base itself is not a file below it"
        );
        assert!(!is_under("C:\\Program Files\\..\\Users\\a.dll", pf), "a parent segment");
        assert!(!is_under("C:\\Users\\me\\Program Files\\a.dll", pf));
        assert!(!is_under("D:\\Program Files\\a.dll", pf));
        assert!(!is_under("C:\\Program Files\\a.dll", ""));
    }

    #[test]
    fn a_reg_sz_value_is_nul_terminated_utf16() {
        assert_eq!(reg_sz_bytes("ab"), vec![b'a', 0, b'b', 0, 0, 0]);
    }
}
