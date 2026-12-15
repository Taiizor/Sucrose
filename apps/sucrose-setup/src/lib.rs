//! The Sucrose setup (SVC-04): one executable that carries its own package (the overlay of `sucrose_update::package`),
//! verifies it and installs it into `<LocalAppData>\Sucrose\App` with a stage, verify and swap that rolls back on any failure
//! (D-04, D-09).
//!
//! The crate holds no OS `cfg` and no `unsafe`: every OS call goes through `sucrose_platform::install` and std, so it builds
//! and its tests (which run the engine on a temp root with a fake [`install::InstallOs`]) run on every OS. The migration of a C# install
//! (the classic folders in the swap, the startup entry, the shortcuts, the Uninstall entry; [`migrate`], [`startup`], [`shell`]) is
//! part of the install. The setup window ([`ui`], 05-88) shows the pages of an install in the OS language; the uninstaller ([`uninstall`],
//! 05-90, D-10) removes a Rust install, every startup entry and machine-wide entry of Sucrose, and (when chosen) the data folder.

// The texts of the window: `locales/setup.en.yml` (the `Setup.*` keys) and the legacy `Undo.*` keys of the 25 languages.
rust_i18n::i18n!("locales", fallback = "en");

pub mod args;
pub mod consent;
pub mod i18n;
pub mod install;
pub mod layout;
pub mod migrate;
pub mod payload;
pub mod prereq;
pub mod shell;
pub mod startup;
pub mod ui;
pub mod uninstall;
