//! The folders of the spike. The data folder is created by the elevated installer, never by the DLL (D-17).

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_ProgramData, FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::GUID;

/// The file name of the provider DLL.
pub const DLL_FILE_NAME: &str = "sucrose_lockscreen_spike.dll";

/// The config file name inside the data folder.
pub const CONFIG_FILE_NAME: &str = "config.json";

/// The log file name inside the Logs folder; the installer creates the file, the DLL only appends to it.
pub const LOG_FILE_NAME: &str = "spike.log";

/// A known folder as a path (`None` when the shell cannot resolve it).
fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `id` points to a valid GUID for the call; on success the shell returns a NUL-terminated wide string that
    // this function copies and then frees exactly once with CoTaskMemFree, as the API requires.
    unsafe {
        let wide = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = wide.to_string().ok();
        CoTaskMemFree(Some(wide.0.cast_const().cast()));
        text.map(PathBuf::from)
    }
}

/// `%ProgramData%` (usually `C:\ProgramData`).
#[must_use]
pub fn program_data() -> Option<PathBuf> {
    known_folder(&FOLDERID_ProgramData)
}

/// `%ProgramFiles%` of the native architecture.
#[must_use]
pub fn program_files() -> Option<PathBuf> {
    known_folder(&FOLDERID_ProgramFiles)
}

/// `%ProgramData%\Sucrose`, the parent of the data folder.
#[must_use]
pub fn data_parent() -> Option<PathBuf> {
    program_data().map(|base| base.join("Sucrose"))
}

/// `%ProgramData%\Sucrose\LockScreenSpike`: config, logs and the legacy backup (admin and SYSTEM only).
#[must_use]
pub fn data_dir() -> Option<PathBuf> {
    data_parent().map(|parent| parent.join("LockScreenSpike"))
}

/// The folder the DLL appends its log to.
#[must_use]
pub fn logs_dir() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("Logs"))
}

/// The log file the DLL appends to.
#[must_use]
pub fn log_file() -> Option<PathBuf> {
    logs_dir().map(|dir| dir.join(LOG_FILE_NAME))
}

/// The config file of the spike.
#[must_use]
pub fn config_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join(CONFIG_FILE_NAME))
}

/// `%ProgramFiles%\Sucrose\LockScreenSpike`: where the installer copies the DLL.
#[must_use]
pub fn install_dir() -> Option<PathBuf> {
    program_files().map(|base| base.join("Sucrose").join("LockScreenSpike"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_resolve_and_nest() {
        let data = data_dir().expect("ProgramData resolves");
        assert!(data.ends_with("Sucrose\\LockScreenSpike"), "{}", data.display());
        assert!(logs_dir().expect("logs").ends_with("LockScreenSpike\\Logs"));
        assert!(config_file().expect("config").ends_with(CONFIG_FILE_NAME));
        let install = install_dir().expect("ProgramFiles resolves");
        assert!(install.ends_with("Sucrose\\LockScreenSpike"), "{}", install.display());
    }
}
