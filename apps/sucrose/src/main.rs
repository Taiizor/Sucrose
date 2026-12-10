//! The Sucrose binary (D-008): the service by default, a wallpaper renderer with `--render <slot>`.
//!
//! The renderer is the same executable started by the service, so the service itself stays small and never loads an
//! engine (D-017). Release builds use the Windows GUI subsystem, so neither mode opens a console window.
//!
//! CEF subprocesses are this executable too (D-32): CEF relaunches it with `--type=...`, and such a command line goes to
//! CEF's own entry before any Sucrose code runs. `libcef.dll` is delay-loaded (`build.rs`), so the service and the mpv
//! renderers never map it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analytic;
mod backup;
mod clean;
mod crash;
mod cycling;
mod data_hub;
mod discord;
mod engines;
mod fullscreen;
mod governor;
mod i18n;
mod install;
mod keep_awake;
mod library_ops;
mod lifecycle;
mod logs;
mod modules;
mod notices;
mod os_wallpaper;
mod placement;
mod portal_link;
mod privacy;
mod render;
mod service;
mod settings_host;
mod signals;
mod sound;
mod startup;
mod store_ops;
mod supervisor;
mod system_ops;
mod telemetry;
mod theme_ops;
mod theme_preview;
mod topology;
mod tray_menu;

use std::process::ExitCode;

use anyhow::Context as _;
use sucrose_core::crash_report::AppKind;
use sucrose_platform::ElevatedVerb;

// The service's own locale set (D-24): the legacy Launcher texts and the service's keys. Missing texts read in English.
rust_i18n::i18n!("locales", fallback = "en");

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Mode {
    /// No argument: the service, which opens the Portal at start. `--no-portal` (given by a Portal that starts the
    /// service itself, D-12) keeps it from opening another one.
    Service {
        /// Whether the service opens the Portal when it starts.
        open_portal: bool,
    },
    /// `--render <slot>`: a renderer for that slot.
    Render(u8),
    /// `--elevated <verb>`: the elevated helper of Priority startup (D-36). The service starts it through the OS's own
    /// elevation prompt; it does one fixed verb on the machine-wide Userinit value and exits with a code.
    Elevated(ElevatedVerb),
}

/// Reads the arguments (without the program name). Anything but no argument, `--no-portal`, `--render <slot>` or
/// `--elevated <verb>` is an error, so a typo in a spawn argument cannot silently start a service instead of a renderer.
/// The only text the elevated mode takes is one of the fixed verbs: a path or any other word is refused (T-05-17).
fn parse_mode(args: &[String]) -> Result<Mode, String> {
    match args {
        [] => Ok(Mode::Service { open_portal: true }),
        [flag] if flag == "--no-portal" => Ok(Mode::Service { open_portal: false }),
        [flag, slot] if flag == "--render" => slot
            .parse()
            .map(Mode::Render)
            .map_err(|_| "the renderer slot must be a number from 0 to 255".to_owned()),
        [flag, verb] if flag == "--elevated" => ElevatedVerb::parse(verb)
            .map(Mode::Elevated)
            .ok_or_else(|| "the elevated mode takes one of its fixed verbs and nothing else".to_owned()),
        _ => Err(format!(
            "unknown arguments ({} given); use no argument, --no-portal, --render <slot> or --elevated <verb>",
            args.len()
        )),
    }
}

/// The exit code for a command line that cannot be understood.
const EXIT_USAGE: u8 = 64;

fn main() -> anyhow::Result<ExitCode> {
    // First of all: a CEF subprocess (`--type=...`) never reaches the log, the single-instance check or the parser.
    if let Some(code) = sucrose_engine_cef::run_if_subprocess() {
        return Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_mode(&args) {
        // The elevated helper opens no window, starts no service, writes no log file and reads neither the settings
        // nor the data folder: it holds rights the service does not, so it does one fixed job and ends (D-36).
        Ok(Mode::Elevated(verb)) => Ok(ExitCode::from(sucrose_platform::run_verb(verb))),
        Ok(Mode::Render(slot)) => {
            let _log = sucrose_log::init(&format!("Renderer-{slot}"))?;
            crash::install(AppKind::Renderer);
            render::run(slot)
        }
        Ok(Mode::Service { open_portal }) => {
            let _log = sucrose_log::init("Service")?;
            crash::install(AppKind::Service);
            tracing::info!(open_portal, pid = std::process::id(), "the service is starting");
            service::run(open_portal).map(|()| ExitCode::SUCCESS)
        }
        // A bad elevated command line ends quietly too: it may run with rights, and it has no log to write to.
        Err(_) if args.first().is_some_and(|flag| flag == "--elevated") => Ok(ExitCode::from(EXIT_USAGE)),
        Err(message) => {
            // The release build has no console, so the log is the only place the reason can be read.
            let _log = sucrose_log::init("Service").context("cannot start the log to report a bad command line")?;
            tracing::error!(%message, "the command line is not understood, nothing was started");
            Ok(ExitCode::from(EXIT_USAGE))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn no_argument_is_the_service_and_a_render_flag_with_a_slot_is_a_renderer() {
        assert_eq!(parse_mode(&args(&[])), Ok(Mode::Service { open_portal: true }));
        assert_eq!(parse_mode(&args(&["--render", "3"])), Ok(Mode::Render(3)));
    }

    #[test]
    fn no_portal_is_the_service_that_opens_no_portal() {
        assert_eq!(
            parse_mode(&args(&["--no-portal"])),
            Ok(Mode::Service { open_portal: false })
        );
    }

    #[test]
    fn a_cef_subprocess_command_line_never_reaches_the_sucrose_parser() {
        let cef: Vec<OsString> = ["--type=gpu-process", "--lang=en-US"]
            .iter()
            .map(OsString::from)
            .collect();
        // The strict parser would refuse this command line, so only the order in `main` keeps CEF's relaunches alive.
        assert!(parse_mode(&args(&["--type=gpu-process", "--lang=en-US"])).is_err());
        assert!(sucrose_engine_cef::is_cef_subprocess(&cef));
        // Every command line the parser accepts stays Sucrose's.
        for ours in [
            &[][..],
            &["--no-portal"],
            &["--render", "2"],
            &["--elevated", "userinit-add"],
        ] {
            let ours: Vec<OsString> = ours.iter().map(OsString::from).collect();
            assert!(!sucrose_engine_cef::is_cef_subprocess(&ours), "{ours:?}");
        }
        // The routing order itself: the subprocess entry is called before the parser in `main`.
        let source = include_str!("main.rs");
        let body = &source[source.find("fn main()").expect("main exists")..];
        let entry = body
            .find("sucrose_engine_cef::run_if_subprocess()")
            .expect("main routes CEF");
        let parser = body.find("parse_mode(&args)").expect("main parses");
        let log = body.find("sucrose_log::init").expect("main starts the log");
        assert!(
            entry < parser && entry < log,
            "run_if_subprocess must be the first thing main does"
        );
    }

    #[test]
    fn elevated_takes_the_two_fixed_verbs() {
        assert_eq!(
            parse_mode(&args(&["--elevated", "userinit-add"])),
            Ok(Mode::Elevated(ElevatedVerb::UserinitAdd))
        );
        assert_eq!(
            parse_mode(&args(&["--elevated", "userinit-remove"])),
            Ok(Mode::Elevated(ElevatedVerb::UserinitRemove))
        );
    }

    #[test]
    fn elevated_refuses_an_unknown_verb_a_path_and_an_extra_argument() {
        for bad in [
            &["--elevated"][..],
            &["--elevated", "userinit-ad"],
            &["--elevated", "USERINIT-ADD"],
            &["--elevated", r"C:\x"],
            &["--elevated", r"C:\Windows\System32\userinit.exe"],
            &["--elevated", "userinit-add", "extra"],
            &["--elevated", "userinit-add", r"C:\x"],
            &["--elevated", "--render", "1"],
            &["--no-portal", "--elevated", "userinit-add"],
            &["userinit-add"],
        ] {
            assert!(parse_mode(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn elevated_is_routed_before_the_log_and_the_service() {
        let source = include_str!("main.rs");
        let body = &source[source.find("fn main()").expect("main exists")..source.find("#[cfg(test)]").expect("tests")];
        let elevated = body
            .find("Mode::Elevated(verb)")
            .expect("main routes the elevated mode");
        let first_log = body.find("sucrose_log::init").expect("main starts the log");
        assert!(elevated < first_log, "the elevated helper writes no log file");
        let arm = &body[elevated..body.find("Ok(Mode::Render").expect("render arm")];
        assert!(
            !arm.contains("sucrose_log") && !arm.contains("service::run") && !arm.contains("settings"),
            "{arm}"
        );
    }

    #[test]
    fn anything_else_is_refused_instead_of_starting_the_service() {
        for bad in [
            &["--render"][..],
            &["--render", "1", "extra"],
            &["--render", "256"],
            &["--render", "x"],
            &["--rendr", "1"],
            &["something"],
            &["--no-portal", "x"],
            &["--no-portal", "--no-portal"],
            &["--no-portal", "--render", "1"],
            &["--no-porta"],
        ] {
            assert!(parse_mode(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
