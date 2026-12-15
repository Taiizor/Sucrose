//! The shortcuts and the Apps and features entry the setup takes over (SVC-04, D-04).
//!
//! The C# bundle wrote the shortcut `Sucrose Wallpaper Engine.lnk` on the Desktop and in Programs and the Uninstall entry
//! (`Main.xaml.cs`); the Rust setup writes the same names pointing at `App\sucrose.exe` and `App\sucrose-setup.exe`, so a
//! classic user keeps both. The calls go through [`InstallOs`], so the tests fake them.

use std::{fs, path::Path};

use sucrose_platform::install::{SHORTCUT_NAME, UninstallValues};

use crate::{install::InstallOs, layout::Layout};

/// The setup program of the installed App: the target of the uninstall strings.
#[must_use]
pub fn setup_exe(layout: &Layout) -> std::path::PathBuf {
    layout.app().join("sucrose-setup.exe")
}

/// The size of the files below `dir` in KB, rounded up and at most `u32::MAX` (the legacy bundle wrote the setup file's size).
#[must_use]
pub fn folder_size_kb(dir: &Path) -> u32 {
    fn bytes(dir: &Path) -> u64 {
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .map(|entry| match entry.file_type() {
                Ok(kind) if kind.is_dir() => bytes(&entry.path()),
                Ok(_) => entry.metadata().map_or(0, |meta| meta.len()),
                Err(_) => 0,
            })
            .sum()
    }
    u32::try_from(bytes(dir).div_ceil(1024)).unwrap_or(u32::MAX)
}

/// The values of the Apps and features entry for the install `layout` of `version`.
#[must_use]
pub fn uninstall_values(layout: &Layout, version: &str) -> UninstallValues {
    UninstallValues {
        display_version: version.to_owned(),
        setup_path: setup_exe(layout),
        install_location: layout.root().to_path_buf(),
        display_icon: layout.service_exe(),
        estimated_size_kb: folder_size_kb(&layout.app()),
    }
}

/// Writes the Desktop and Programs shortcuts (target and icon `App\sucrose.exe`).
///
/// # Errors
/// The text of the first call that failed.
pub fn write_shortcuts(os: &dyn InstallOs, layout: &Layout) -> Result<(), String> {
    let folders = os.shell_folders()?;
    let service = layout.service_exe();
    for folder in [&folders.desktop, &folders.programs] {
        os.create_shortcut(&folder.join(SHORTCUT_NAME), &service, &service)?;
    }
    Ok(())
}

/// Writes the Apps and features entry.
///
/// # Errors
/// The text of the call that failed.
pub fn write_uninstall_entry(os: &dyn InstallOs, layout: &Layout, version: &str) -> Result<(), String> {
    os.write_uninstall_entry(&uninstall_values(layout, version))
}
