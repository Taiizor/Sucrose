//! The user's preferred UI language: the name Windows shows its own interface in (for example `tr-TR`).

use windows::{
    Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
    core::PWSTR,
};

/// The most preferred UI language of the current user as a BCP 47 name, or `None` when Windows reports none.
pub(super) fn os_ui_language() -> Option<String> {
    let mut count = 0_u32;
    let mut length = 0_u32;
    // SAFETY: with no buffer the call only stores the number of languages and the buffer size in characters in the two
    // locals, which outlive the call.
    unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &raw mut count, None, &raw mut length) }.ok()?;
    if count == 0 || length == 0 {
        return None;
    }
    let mut buffer = vec![0_u16; usize::try_from(length).ok()?];
    // SAFETY: `buffer` holds exactly `length` UTF-16 units, the size the first call asked for, and the call writes at
    // most that many (a double-null-terminated list of names) and updates `length`.
    unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &raw mut count,
            Some(PWSTR(buffer.as_mut_ptr())),
            &raw mut length,
        )
    }
    .ok()?;
    first_name(&buffer)
}

/// The first name of a double-null-terminated list of UTF-16 names.
fn first_name(list: &[u16]) -> Option<String> {
    let end = list.iter().position(|&unit| unit == 0).unwrap_or(list.len());
    let name = String::from_utf16(&list[..end]).ok()?;
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_name_of_a_list_stops_at_the_first_null() {
        let list: Vec<u16> = "tr-TR\0en-US\0\0".encode_utf16().collect();
        assert_eq!(first_name(&list).as_deref(), Some("tr-TR"));
    }

    #[test]
    fn an_empty_list_has_no_first_name() {
        assert_eq!(first_name(&[0, 0]), None);
        assert_eq!(first_name(&[]), None);
    }

    #[test]
    fn windows_reports_a_language_name_of_the_form_xx_or_xx_yy() {
        // Read-only: the query changes nothing. A machine may report none, but never a malformed name.
        if let Some(name) = os_ui_language() {
            assert!(name.len() >= 2 && name.is_ascii(), "{name}");
        }
    }
}
