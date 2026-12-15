//! The Sucrose setup (SVC-04): one executable that carries its own package (the overlay of `sucrose_update::package`),
//! verifies it and installs it into `<LocalAppData>\Sucrose\App` with a stage, verify and swap that rolls back on any failure
//! (D-04, D-09).
//!
//! The crate holds no OS `cfg` and no `unsafe`: every OS call goes through `sucrose_platform::install` and std, so it builds
//! and its tests (which run the engine on a temp root with a fake [`install::InstallOs`]) run on every OS. The migration of a C# install
//! (the classic folders in the swap, the startup entry, the shortcuts, the Uninstall entry; [`migrate`], [`startup`], [`shell`]) is
//! part of the install; the window and the uninstaller come with later plans.

pub mod args;
pub mod consent;
pub mod install;
pub mod layout;
pub mod migrate;
pub mod payload;
pub mod shell;
pub mod startup;
