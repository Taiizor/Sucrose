//! The product name and the maker of this computer from the SMBIOS strings Windows keeps in the registry
//! (`HKLM\HARDWARE\DESCRIPTION\System\BIOS`, `SystemProductName` and `SystemManufacturer`): the same firmware source WMI's
//! `Win32_ComputerSystem` reads, without starting WMI. Only read (`KEY_QUERY_VALUE`); nothing is written (D-011, 05-58).

use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_WOW64_64KEY, REG_EXPAND_SZ, REG_SZ, RegOpenKeyExW,
        },
    },
    core::PCWSTR,
};

use super::prereq::{Key, read_value, text, wide};
use crate::DeviceNames;

/// The key the firmware strings live under.
const BIOS_KEY: &str = r"HARDWARE\DESCRIPTION\System\BIOS";

/// The most characters (UTF-16 code units, as the server counts them) the Analytic and the crash post take for a name.
const MAX_UNITS: usize = 250;

/// The two names, each `None` when the key or the value is missing or empty.
pub(crate) fn device_names() -> DeviceNames {
    let subkey = wide(BIOS_KEY);
    let mut handle = HKEY::default();
    // SAFETY: `subkey` is NUL-terminated and outlives the call; `handle` is a valid out pointer; the key is opened with
    // read-only access (KEY_QUERY_VALUE) in the 64-bit view, which is where the firmware strings are.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_QUERY_VALUE | KEY_WOW64_64KEY,
            &raw mut handle,
        )
    };
    if status != ERROR_SUCCESS {
        return DeviceNames::default();
    }
    let key = Key(handle);
    let read = |name: &str| {
        read_value(&key, name)
            .filter(|(kind, _)| *kind == REG_SZ || *kind == REG_EXPAND_SZ)
            .and_then(|(_, bytes)| clean(&text(&bytes)))
    };
    DeviceNames {
        model: read("SystemProductName"),
        manufacturer: read("SystemManufacturer"),
    }
}

/// `value` trimmed and cut at [`MAX_UNITS`] UTF-16 code units (never inside a character); `None` when nothing is left.
fn clean(value: &str) -> Option<String> {
    let mut units = 0;
    let mut kept = String::new();
    for character in value.trim().chars() {
        units += character.len_utf16();
        if units > MAX_UNITS {
            break;
        }
        kept.push(character);
    }
    let kept = kept.trim_end().to_owned();
    (!kept.is_empty()).then_some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_reads_the_bios_values_or_none() {
        let names = device_names();

        // Only the shape is checked: the values belong to the person's computer and are never written down.
        for value in [&names.model, &names.manufacturer].into_iter().flatten() {
            assert!(!value.is_empty());
            assert_eq!(value.trim(), value, "trimmed");
            assert!(value.encode_utf16().count() <= MAX_UNITS, "at most 250 characters");
        }
        assert!(
            names.model.is_some() && names.manufacturer.is_some(),
            "a Windows computer has both firmware strings"
        );
        assert_eq!(
            crate::device_names(),
            names,
            "the public function reads the same source"
        );
    }

    #[test]
    fn a_name_is_trimmed_cut_at_250_units_and_never_empty() {
        assert_eq!(clean("  Some Model "), Some("Some Model".to_owned()));
        assert_eq!(clean("   "), None);
        assert_eq!(clean(""), None);
        let long = "x".repeat(300);
        assert_eq!(clean(&long).map(|value| value.len()), Some(250));
        // A character of two units that would cross the limit is dropped whole.
        let astral = format!("{}{}", "y".repeat(249), "\u{1F600}");
        assert_eq!(clean(&astral).map(|value| value.encode_utf16().count()), Some(249));
    }
}
