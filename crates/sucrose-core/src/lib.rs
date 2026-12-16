//! Platform-independent building blocks shared by every Sucrose crate.
//!
//! This crate must not contain OS-specific code (see `docs/ARCHITECTURE.md`).

/// Theme archives: the legacy check, safe extraction and export (THEM-04, THEM-05, FMT-04).
pub mod archive;
/// The legacy field rules of a theme's texts, shared by Create, Edit and the archive check (THEM-01, THEM-02).
pub mod author;
/// The alphabetical order of a UI language (D-057).
pub mod collation;
/// Live-data templates of themes (`SucroseCompatible.json`).
pub mod compatible;
/// The legacy crash report model, its folder and its atomic write (SVC-05).
pub mod crash_report;
/// The folder guard of Web and Application themes: known folders, drive roots and size limits are refused before a copy (D-25).
pub mod guard;
/// The 25 UI languages, their names and directions, and the choice between a stored code and the OS language.
pub mod language;
pub mod library;
/// The lock screen contract shared by the credential-provider DLL, the elevated helper and the service (DESK-10, D-068).
pub mod lock_screen;
pub mod paths;
pub mod process_lists;
/// Property lists of themes (`SucroseProperties.json`).
pub mod properties;
pub mod settings;
/// The `SucroseStore.json` marker of an installed store theme.
pub mod store_marker;
pub mod theme;
pub mod version;

/// Product name used for folders, log files and identifiers.
pub const APP_NAME: &str = "Sucrose";

/// Product name shown to users.
pub const APP_LONG_NAME: &str = "Sucrose Wallpaper Engine";

/// Version of the running build: the four-part `SUCROSE_BUILD_VERSION` a packaging build sets (05-91; the build script of each
/// binary refuses a malformed one), else the workspace version. `option_env!` is tracked by cargo, so changing the variable
/// rebuilds this crate and everything that depends on it.
pub const VERSION: &str = match option_env!("SUCROSE_BUILD_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
