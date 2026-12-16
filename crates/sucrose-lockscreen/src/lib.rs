//! Sucrose lock screen (DESK-10, D-15, D-068): the credential-provider DLL that LogonUI loads.
//!
//! The provider has no tile (0 fields, 0 credentials, no default, no auto-logon); it exists so that LogonUI loads this
//! DLL. Whatever the DLL does for the lock screen starts from `SetUsageScenario` (never from a DLL entry that runs under
//! the loader lock: this crate defines no `DllMain`), only inside `LogonUI.exe` and only when the folder the DLL was loaded
//! from passed the protected-folder check ([`trust`]). Registration is the elevated helper's job (05-112): the DLL has no
//! registration export.
//!
//! This crate is an FFI crate in the sense of CLAUDE.md non-negotiable 5: it implements a COM credential provider and
//! reads ACLs, which is the rule that lets it use `unsafe` (D-011, D-039); every unsafe block has a `// SAFETY:` comment.
//! Its dependencies are only `windows`, `windows-core`, `sucrose-core` and `image` (the GIF decoder, plus `serde_json` and
//! `thiserror` for the records). On macOS and Linux the library holds only the pure modules: [`session`], [`driver`],
//! [`canvas`], [`gif`] and the pure part of [`video`].
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper, through the Round A spike
//! (`exp/LockScreen/Sucrose.LockScreenSpike`); modified: ported from C++/Windhawk to Rust, the LogonUI host check, the
//! protected-folder check and the crash guard around every entry point, and the clean end of the session at the unlock
//! (D-19).
//!
//! Safety design (05-RESEARCH T7): every `extern "system"` entry runs inside `catch_unwind` and returns a benign value, the
//! DLL reads only the folder it was installed in and only after [`trust::folder_is_trusted`] passed, and it never creates a
//! folder or a file outside it.

#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

pub mod audio;
#[cfg(windows)]
pub mod cache;
pub mod canvas;
pub mod driver;
pub mod gif;
#[cfg(windows)]
pub mod hook;
#[cfg(windows)]
pub mod paths;
#[cfg(windows)]
pub mod provider;
#[cfg(windows)]
pub mod record;
pub mod session;
#[cfg(windows)]
pub mod trust;
pub mod video;
// The generated Windows.UI.Xaml bindings, copied from the spike (the `windows` crate has no Windows.UI.Xaml namespace);
// rustfmt leaves the generated file as the spike has it.
#[cfg(windows)]
#[rustfmt::skip]
#[allow(warnings, clippy::all, clippy::pedantic, unsafe_op_in_unsafe_fn)]
mod xaml;
