//! `sucrose-setup.exe`: the installer and the uninstaller. A silent start (`-s`, `/s`, `-silent`, `/silent`, D-06, and the updater's `--update`)
//! installs without a window; any other start opens the setup window (05-88; `--no-focus` opens it without taking the focus, for
//! automated checks). `--uninstall` (the target of the Uninstall entry's `UninstallString`; with `-s` the quiet form of
//! `QuietUninstallString`) removes a Rust install (05-90, D-10) from a temporary copy of itself.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use sucrose_setup::{
    args::{self, Args},
    install::{self, RealOs},
    layout::Layout,
    payload,
    ui::{self, RunOptions, host::RealHost, uninstall::RealUninstallHost},
    uninstall::{self, Choice, RealUninstallOs, UninstallOutcome},
};

/// The exit code of a completed install.
const EXIT_OK: u8 = 0;
/// The exit code of an install that failed or was refused (the previous install is as it was).
const EXIT_FAILED: u8 = 1;
/// The exit code for a command line that cannot be understood (the helper's value too).
const EXIT_USAGE: u8 = 64;

fn run(args: &[String], silent_update: bool) -> u8 {
    tracing::info!("setup started args={} update={silent_update}", args.join(" "));
    let layout = match Layout::for_current_user() {
        Ok(layout) => layout,
        Err(error) => {
            tracing::error!(%error, "setup cannot find the install folder");
            return EXIT_FAILED;
        }
    };
    let mut package = match payload::open_own() {
        Ok(package) => package,
        Err(error) => {
            tracing::error!(%error, "setup cannot read its package");
            return EXIT_FAILED;
        }
    };
    match install::run_install(&layout, &mut package, &RealOs::new(), &mut |_| {}) {
        Ok(_) => EXIT_OK,
        Err(error) => {
            tracing::error!(%error, "setup failed");
            EXIT_FAILED
        }
    }
}

/// The uninstall mode. A setup that lies inside the install root first starts a temporary copy of itself and ends; the copy removes
/// (the quiet form keeps the data, like Keep Settings: the legacy quiet uninstall did nothing, D-10) and deletes itself after it ends.
fn run_uninstall(args: &[String], parsed: Args) -> u8 {
    tracing::info!("uninstall mode args={}", args.join(" "));
    let layout = match Layout::for_current_user() {
        Ok(layout) => layout,
        Err(error) => {
            tracing::error!(%error, "uninstall cannot find the install folder");
            return EXIT_FAILED;
        }
    };
    let os = RealUninstallOs::new();
    let exe: PathBuf = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            tracing::error!(%error, "uninstall cannot find its own file");
            return EXIT_FAILED;
        }
    };
    if uninstall::runs_from_root(&layout, &exe, args) {
        // The Rust-install check comes before anything is copied: a root without one is left alone.
        if !uninstall::rust_install_present(&layout, &os) {
            return EXIT_OK;
        }
        return match uninstall::relaunch_from_temp(&layout, &exe, args, &std::env::temp_dir(), &os) {
            Ok(_) => EXIT_OK,
            Err(error) => {
                tracing::error!(%error, "uninstall cannot start its temporary copy");
                EXIT_FAILED
            }
        };
    }
    let code = if parsed.silent {
        match uninstall::run_uninstall(&layout, Choice::KeepSettings, true, &os) {
            UninstallOutcome::Removed | UninstallOutcome::NotInstalled | UninstallOutcome::EntryLeft(_) => EXIT_OK,
            UninstallOutcome::Failed(_) => EXIT_FAILED,
        }
    } else {
        // The dialog looks for a Rust install first and shows the not-installed page when there is none.
        ui::uninstall::run_uninstall_window(Arc::new(RealUninstallHost::new()), parsed.no_focus);
        EXIT_OK
    };
    if parsed.relaunched {
        uninstall::delete_copy_after_exit(&layout, &exe, &os);
    }
    code
}

fn main() -> ExitCode {
    // A non-Unicode argument becomes U+FFFD text, which no flag matches, so it ends as a usage error.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let Ok(parsed) = args::parse(&args) else {
        return ExitCode::from(EXIT_USAGE);
    };
    // Without a log folder the setup still installs; the lines are then not written anywhere.
    let _log = sucrose_log::init("Setup");
    if parsed.uninstall {
        return ExitCode::from(run_uninstall(&args, parsed));
    }
    if parsed.silent {
        return ExitCode::from(run(&args, parsed.update));
    }
    tracing::info!("setup started args={} window", args.join(" "));
    ui::run_window(
        Arc::new(RealHost::new()),
        RunOptions {
            update: parsed.update,
            no_focus: parsed.no_focus,
        },
    );
    ExitCode::from(EXIT_OK)
}
