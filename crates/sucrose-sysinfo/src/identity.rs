//! The three values the legacy identity of the Soferity posts is made of (SVC-06, D-32): the user name, the computer model and the
//! SID of the current user (legacy `User.GetName`, `GetModel` and `GetIdentifier`). They are personal data: this module only
//! reads them, the caller hashes them into the GUID that is sent, and nothing here logs or prints them (`Debug` hides them).
//!
//! Windows reads the three values as the C# app does; each one the OS does not give is the legacy text `Default`. macOS and
//! Linux have no provider until Phases 6 and 7 define their inputs (D-018): the call reports [`SysInfoError::Unsupported`].

use std::fmt;

use crate::SysInfoError;

/// What the legacy code writes when a value cannot be read (`Readonly.General.Default`).
pub const UNREADABLE: &str = "Default";

/// The inputs of the identity GUID: `<user name>-<model>-<identifier>`.
#[derive(Clone, PartialEq, Eq)]
pub struct IdentityInputs {
    /// The user name (`Environment.UserName`).
    pub user_name: String,
    /// The computer model (WMI `Win32_ComputerSystem.Model`).
    pub model: String,
    /// The SID of the user the process runs as, in its text form.
    pub identifier: String,
}

impl fmt::Debug for IdentityInputs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("IdentityInputs { .. }")
    }
}

/// A value as the legacy `SSSHM.Check` reads it: trimmed, and `Default` when nothing is left.
#[cfg_attr(not(windows), allow(dead_code))]
fn text_or_default(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        UNREADABLE.to_owned()
    } else {
        value.to_owned()
    }
}

/// Reads the identity inputs now. The caller keeps what it needs: they do not change while the service runs.
///
/// # Errors
///
/// [`SysInfoError::Unsupported`] on an OS without a provider.
pub fn identity_inputs() -> Result<IdentityInputs, SysInfoError> {
    read()
}

#[cfg(windows)]
fn read() -> Result<IdentityInputs, SysInfoError> {
    Ok(IdentityInputs {
        user_name: windows_impl::user_name().unwrap_or_else(|| UNREADABLE.to_owned()),
        model: windows_impl::model().map_or_else(|| UNREADABLE.to_owned(), |model| text_or_default(&model)),
        identifier: windows_impl::sid_text().unwrap_or_else(|| UNREADABLE.to_owned()),
    })
}

#[cfg(not(windows))]
fn read() -> Result<IdentityInputs, SysInfoError> {
    Err(SysInfoError::Unsupported("the identity of this computer"))
}

#[cfg(windows)]
mod windows_impl {
    use windows::{
        Win32::{
            Foundation::{HANDLE, HLOCAL, LocalFree},
            Security::{
                Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
            },
            System::{
                Threading::{GetCurrentProcess, OpenProcessToken},
                WindowsProgramming::GetUserNameW,
            },
        },
        core::{Owned, PWSTR},
    };

    use crate::wmi_info::query;

    /// The most characters a Windows user name has (`UNLEN`), without the terminating null.
    const USER_NAME_MAX: usize = 256;

    /// `Environment.UserName`: `GetUserNameW`. `None` when the call fails.
    pub(super) fn user_name() -> Option<String> {
        let mut buffer = [0_u16; USER_NAME_MAX + 1];
        let mut size = buffer.len() as u32;
        // SAFETY: `buffer` holds `size` UTF-16 units and `size` is a valid out pointer; the call writes at most `size` units
        // and sets `size` to the count including the terminating null.
        unsafe { GetUserNameW(Some(PWSTR(buffer.as_mut_ptr())), &raw mut size) }.ok()?;
        let length = (size as usize).saturating_sub(1).min(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..length]))
    }

    /// `Win32_ComputerSystem.Model` of the first instance. `None` when WMI gives no instance.
    pub(super) fn model() -> Option<String> {
        let row = query::first_instance("Win32_ComputerSystem", "Model").ok()?;
        Some(query::text(&row, "Model"))
    }

    /// The SID of the process token's user in its text form (`WindowsIdentity.GetCurrent().User.Value`). `None` when any call fails.
    pub(super) fn sid_text() -> Option<String> {
        let mut handle = HANDLE::default();
        // SAFETY: `handle` is a valid out pointer; the current-process pseudo handle needs no closing.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut handle) }.ok()?;
        // SAFETY: the call returned a token handle that nothing else owns; `Owned` closes it once.
        let token = unsafe { Owned::new(handle) };

        let mut needed = 0_u32;
        // The first call only asks for the size: it fails with a too-small buffer and sets `needed`.
        // SAFETY: no buffer is passed with a length of 0, and `needed` is a valid out pointer.
        let _ = unsafe { GetTokenInformation(*token, TokenUser, None, 0, &raw mut needed) };
        if needed == 0 {
            return None;
        }
        // Eight-byte units, so the buffer is aligned for TOKEN_USER.
        let mut buffer = vec![0_u64; (needed as usize).div_ceil(8)];
        // SAFETY: `buffer` holds at least `needed` bytes and `needed` is a valid out pointer.
        unsafe {
            GetTokenInformation(
                *token,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                needed,
                &raw mut needed,
            )
        }
        .ok()?;
        // SAFETY: the call filled the buffer with a TOKEN_USER, which the aligned buffer is large enough for; the SID it points
        // to lives in the same buffer, which outlives this use.
        let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };

        let mut text = PWSTR::null();
        // SAFETY: `user.User.Sid` is a valid SID in `buffer`; `text` is a valid out pointer and receives a LocalAlloc string.
        unsafe { ConvertSidToStringSidW(user.User.Sid, &raw mut text) }.ok()?;
        // SAFETY: the call returned a null-terminated UTF-16 string that is valid until it is freed below.
        let sid = unsafe { text.to_string() }.ok();
        // SAFETY: `text` was allocated by ConvertSidToStringSidW with LocalAlloc and is freed exactly once, after its last use.
        unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
        sid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_trimmed_and_an_empty_one_is_the_legacy_default() {
        assert_eq!(text_or_default("  Model X \r\n"), "Model X");
        assert_eq!(text_or_default(""), UNREADABLE);
        assert_eq!(text_or_default(" \t "), UNREADABLE);
        assert_eq!(UNREADABLE, "Default");
    }

    #[test]
    fn debug_never_shows_the_inputs() {
        let inputs = IdentityInputs {
            user_name: "someone".to_owned(),
            model: "some model".to_owned(),
            identifier: "S-1-5-21-1-2-3-1001".to_owned(),
        };

        let shown = format!("{inputs:?}");

        for secret in [&inputs.user_name, &inputs.model, &inputs.identifier] {
            assert!(!shown.contains(secret.as_str()), "{shown}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn this_machine_has_three_inputs_and_the_sid_is_a_sid() {
        let inputs = identity_inputs().expect("Windows has a provider");

        assert!(!inputs.user_name.is_empty());
        assert!(!inputs.model.is_empty());
        assert!(inputs.identifier.starts_with("S-1-"), "the SID text has the SID form");
    }

    #[cfg(not(windows))]
    #[test]
    fn other_systems_report_the_identity_as_unsupported() {
        assert!(matches!(identity_inputs(), Err(SysInfoError::Unsupported(_))));
    }
}
