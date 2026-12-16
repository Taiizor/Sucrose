//! The lock screen contract (DESK-10, D-15, D-055, D-068, D-069): the names, the files and the small models that the
//! credential-provider DLL (`sucrose-lockscreen`), the elevated helper and the service share.
//!
//! Everything here is pure: no OS call, no file access. The DLL runs inside `LogonUI.exe` with SYSTEM rights, so it reads
//! only the folder it was installed in, and every model here is read leniently (unknown fields are ignored, a newer
//! config version is refused) so that an older DLL never misreads a newer helper's file.

/// The CLSID of the Sucrose credential provider in braced text form: the one spelling used for every registry key name
/// (one-way: every registration, uninstaller and updater finds the provider by it, 05-CONTEXT D-01 Round F confirmation 1).
pub const PROVIDER_CLSID: &str = "{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}";

/// The display name of the provider.
pub const PROVIDER_NAME: &str = "Sucrose Lock Screen";

/// The file name of the provider DLL.
pub const DLL_FILE: &str = "sucrose_lockscreen.dll";

/// The folders under `%ProgramFiles%` that hold the DLL, the protected medium copy, the config, the status and the logs.
pub const INSTALL_FOLDERS: [&str; 2] = ["Sucrose", "LockScreen"];

/// The config file name (written by the elevated helper, read by the DLL).
pub const CONFIG_FILE: &str = "Config.json";

/// The status file name (written by the DLL, read by the service).
pub const STATUS_FILE: &str = "Status.json";

/// The crash guard file name (the strikes of the last lock sessions).
pub const GUARD_FILE: &str = "Guard.json";

/// The folder of the protected medium copy.
pub const MEDIA_FOLDER: &str = "Media";

/// The file stem of the protected medium copy inside [`MEDIA_FOLDER`] (the extension is the medium's own).
pub const MEDIUM_STEM: &str = "Medium";

/// The folder of the decoded first frames.
pub const CACHE_FOLDER: &str = "Cache";

/// The folder of the log.
pub const LOGS_FOLDER: &str = "Logs";

/// The log file name inside [`LOGS_FOLDER`].
pub const LOG_FILE: &str = "LockScreen.log";

/// The value of a GUID text as a 128-bit number, in the order `GUID::from_u128` takes it (the hexadecimal digits of the
/// text read as one number; braces and dashes are skipped). A `const fn`, so the DLL builds its GUID from
/// [`PROVIDER_CLSID`] at compile time.
#[must_use]
pub const fn guid_u128(text: &str) -> u128 {
    let bytes = text.as_bytes();
    let mut value: u128 = 0;
    let mut index = 0;
    while index < bytes.len() {
        let digit = match bytes[index] {
            b'0'..=b'9' => bytes[index] - b'0',
            b'a'..=b'f' => bytes[index] - b'a' + 10,
            b'A'..=b'F' => bytes[index] - b'A' + 10,
            _ => {
                index += 1;
                continue;
            }
        };
        value = (value << 4) | digit as u128;
        index += 1;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clsid_is_neither_the_spike_nor_the_legacy_one() {
        // The two foreign CLSIDs are assembled from parts so that no source line carries them whole.
        let spike = ["{5C5047F6", "977C", "449E", "9D72", "B73D5EB9B72F}"].join("-");
        let legacy = ["{7C4B13B8", "439D", "4F18", "A7F0", "18DCEE32A001}"].join("-");
        assert_ne!(PROVIDER_CLSID.to_uppercase(), spike);
        assert_ne!(PROVIDER_CLSID.to_uppercase(), legacy);
        assert_eq!(
            PROVIDER_CLSID,
            PROVIDER_CLSID.to_uppercase(),
            "the one spelling of the registry key names"
        );
        assert!(PROVIDER_CLSID.starts_with('{') && PROVIDER_CLSID.ends_with('}'));
        assert_eq!(guid_u128(PROVIDER_CLSID), 0xEFE3_2BAF_E6CE_4E8E_82D9_33F5_B678_8FD8);
        assert_ne!(guid_u128(PROVIDER_CLSID), guid_u128(&spike));
        assert_ne!(guid_u128(PROVIDER_CLSID), guid_u128(&legacy));
        assert_eq!(PROVIDER_NAME, "Sucrose Lock Screen");
        assert_eq!(DLL_FILE, "sucrose_lockscreen.dll");
        assert_eq!(INSTALL_FOLDERS, ["Sucrose", "LockScreen"]);
    }
}
