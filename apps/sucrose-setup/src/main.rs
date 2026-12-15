//! `sucrose-setup.exe`: the installer and the uninstaller. A silent start (`-s`, `/s`, `-silent`, `/silent`, D-06, and the updater's
//! `--update -s`) installs with no window; any other start opens the setup window (05-88; `--no-focus` opens it without taking the
//! focus, for automated checks). `--update` alone is the updater's start: the window opens on its progress page, and the setup installs
//! with the silent engine when the window cannot open. In an `--update` run every end before the swap starts the installed Sucrose again
//! when none runs, and the exit code is 1 when nothing was installed and 0 when it installed (05-102, G-05-11a). `--uninstall` (the target
//! of the Uninstall entry's `UninstallString`; with `-s` the quiet form of `QuietUninstallString`) removes a Rust install (05-90, D-10)
//! from a temporary copy of itself.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use sucrose_setup::{
    args::{self, Args},
    layout::Layout,
    ui::{self, EXIT_FAILED, EXIT_OK, RunOptions, host::RealHost, uninstall::RealUninstallHost},
    uninstall::{self, Choice, RealUninstallOs, UninstallOutcome},
};

/// The exit code for a command line that cannot be understood (the helper's value too).
const EXIT_USAGE: u8 = 64;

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
        tracing::info!("setup started args={} update={}", args.join(" "), parsed.update);
        return ExitCode::from(ui::run_silent(&RealHost::new(), parsed.update));
    }
    tracing::info!("setup started args={} window", args.join(" "));
    let host = Arc::new(RealHost::new());
    let end = ui::run_window(
        host.clone(),
        RunOptions {
            update: parsed.update,
            no_focus: parsed.no_focus,
        },
    );
    ExitCode::from(ui::after_window(host.as_ref(), end, parsed.update))
}
