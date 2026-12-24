//! CEF engine for web wallpapers (D-013, D-32).
//!
//! The pinned CEF dist is built against through `CEF_PATH`. On Windows `libcef.dll` is delay-loaded by the executables
//! that host CEF; on macOS the framework is loaded at run time ([`loader`]). Only renderers and CEF subprocesses ever
//! load it, so the service and the mpv renderers stay without it. `run_if_subprocess` calls a CEF function only in a
//! CEF subprocess (see [`run_if_subprocess`]).

// Engine/FFI crate: allowed to opt out of the workspace `unsafe_code` lint (D-011).
#![allow(unsafe_code)]

pub mod browser;
pub mod engine;
pub mod loader;
pub mod scheme;

use std::ffi::OsString;

/// Whether this build contains CEF: every target with a pinned dist (D-028) has it, Windows on x86, x86_64 and aarch64
/// (x86 through the patched `cef` of D-052) and macOS on x86_64 and aarch64 (`has_cef`, build.rs).
pub const BUILT: bool = cfg!(has_cef);

/// Whether this is a Windows or macOS target on a processor no pinned dist covers: the availability report calls that a
/// missing architecture, while the other systems simply do not include CEF yet.
pub const NO_BUILD_FOR_ARCHITECTURE: bool = cfg!(all(any(windows, target_os = "macos"), not(has_cef)));

/// The CEF version of the pinned dist (`xtask/engines.toml`), without the commit and Chromium suffix.
pub const CEF_VERSION: &str = "156.0.31";

/// The switch CEF puts on every command line it relaunches this executable with (`--type=renderer`, `gpu-process`, ...).
const SUBPROCESS_SWITCH: &str = "--type=";

/// Whether a command line is a CEF subprocess's: some argument starts with `--type=`. Pure and the same on every
/// target, so the Sucrose binary can ask it before it starts anything.
#[must_use]
pub fn is_cef_subprocess(args: &[OsString]) -> bool {
    args.iter()
        .any(|arg| arg.to_str().is_some_and(|text| text.starts_with(SUBPROCESS_SWITCH)))
}

/// Runs CEF's subprocess entry when this process was started by CEF and returns its exit code; `None` for every other
/// command line, in which case no CEF function was called and CEF was not loaded. Call it first in `main`,
/// before the log, the single-instance check or the command-line parser exist (D-32).
#[must_use]
pub fn run_if_subprocess() -> Option<i32> {
    let args: Vec<OsString> = std::env::args_os().collect();
    if !is_cef_subprocess(&args) {
        return None;
    }
    subprocess::run()
}

#[cfg(has_cef)]
mod subprocess {
    use cef::{args::Args, *};

    // The application object of a CEF subprocess: no customisation yet (the renderer-side script bridge comes with
    // the web wallpaper host).
    wrap_app! {
        struct SubprocessApp;

        impl App {}
    }

    pub(super) fn run() -> Option<i32> {
        // On macOS no CEF function exists before the framework is loaded.
        #[cfg(target_os = "macos")]
        if let Err(error) = load_framework() {
            use std::io::Write as _;

            tracing::error!(%error, "the CEF subprocess cannot start");
            // A subprocess has no log: stderr is all that reaches whoever runs it.
            let _ = writeln!(std::io::stderr(), "sucrose: the CEF subprocess cannot start: {error}");
            return Some(1);
        }
        // CEF requires the API version to be declared before any other call; on Windows this is also the first call
        // that loads libcef.dll, which is why it only ever runs in a CEF subprocess.
        let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
        let args = Args::new();
        let mut app = SubprocessApp::new();
        let code = cef::execute_process(Some(args.as_main_args()), Some(&mut app), std::ptr::null_mut());
        if code < 0 {
            // CEF says this is the browser process although the command line named a subprocess type: never fall
            // through to the Sucrose parser with such a line.
            tracing::error!(code, "CEF did not accept the subprocess command line");
            return Some(1);
        }
        Some(code)
    }

    /// Loads the framework for a helper process. CEF writes its switches in UTF-8; `Args::new` would panic on an argument
    /// that is not.
    #[cfg(target_os = "macos")]
    fn load_framework() -> Result<(), crate::browser::CefError> {
        if std::env::args_os().any(|argument| argument.to_str().is_none()) {
            return Err(crate::browser::CefError::Initialize(
                "a command line argument is not UTF-8".to_owned(),
            ));
        }
        crate::loader::load(crate::loader::Place::Helper).map(drop)
    }
}

/// Targets without a CEF build (other systems and other processors): there are no CEF subprocesses, so nothing is routed.
#[cfg(not(has_cef))]
mod subprocess {
    pub(super) fn run() -> Option<i32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_type_switch_with_a_value_is_a_cef_subprocess() {
        assert!(is_cef_subprocess(&args(&["--type=gpu-process", "--lang=en-US"])));
        assert!(is_cef_subprocess(&args(&[
            "sucrose.exe",
            "--no-sandbox",
            "--type=renderer"
        ])));
        assert!(is_cef_subprocess(&args(&["--type=utility"])));
    }

    #[test]
    fn sucrose_command_lines_are_not_cef_subprocesses() {
        assert!(!is_cef_subprocess(&args(&[])));
        assert!(!is_cef_subprocess(&args(&["--render", "1"])));
        assert!(!is_cef_subprocess(&args(&["--no-portal"])));
        assert!(
            !is_cef_subprocess(&args(&["--type"])),
            "--type without = is not CEF's switch"
        );
        assert!(!is_cef_subprocess(&args(&[
            "--typed=1",
            "type=renderer",
            "-type=renderer"
        ])));
    }

    #[test]
    fn this_test_process_is_not_a_subprocess_and_loads_no_cef() {
        assert_eq!(run_if_subprocess(), None);
    }

    #[test]
    fn the_cef_version_is_the_pinned_one() {
        assert_eq!(CEF_VERSION, "156.0.31");
    }
}
