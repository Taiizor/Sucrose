//! `sucrose-setup.exe`: the installer. This build installs silently (`-s`, `/s`, `-silent`, `/silent`, D-06, and the
//! updater's `--update`); a start without a silent flag is a usage error until the setup window lands (05-88).

use std::process::ExitCode;

use sucrose_setup::{
    args,
    install::{self, RealOs},
    layout::Layout,
    payload,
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

fn main() -> ExitCode {
    // A non-Unicode argument becomes U+FFFD text, which no flag matches, so it ends as a usage error.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let Ok(parsed) = args::parse(&args) else {
        return ExitCode::from(EXIT_USAGE);
    };
    if !parsed.silent {
        return ExitCode::from(EXIT_USAGE);
    }
    // Without a log folder the setup still installs; the lines are then not written anywhere.
    let _log = sucrose_log::init("Setup");
    ExitCode::from(run(&args, parsed.update))
}
