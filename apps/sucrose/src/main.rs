//! The Sucrose binary (D-008): the service by default, a wallpaper renderer with `--render <slot>`, and on macOS the
//! short start at login with `--login`.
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
mod busy;
mod clean;
mod crash;
mod cycling;
mod data_hub;
mod desktop_icons;
mod desktop_state;
mod discord;
mod engines;
mod fullscreen;
mod governor;
mod i18n;
mod install;
mod keep_awake;
mod library_ops;
mod lifecycle;
mod lock_picture;
mod lock_screen;
mod logs;
mod modules;
mod notices;
mod os_wallpaper;
mod permissions;
mod placement;
mod portal_link;
mod power_override;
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
#[cfg(test)]
mod test_log;
mod theme_ops;
mod theme_preview;
mod topology;
mod tray_menu;
mod update;

use std::{
    io,
    process::{Command, ExitCode, Stdio},
    thread,
    time::Duration,
};

use anyhow::Context as _;
use sucrose_core::crash_report::AppKind;
use sucrose_ipc::{portal::Launch, protocol::ToService};
use sucrose_platform::autostart::{FROM_LOGIN_FLAG, LOGIN_FLAG, OFF_ENTRY_STAYS};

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
    /// `--login`, macOS only: what launchd starts at login (06-CONTEXT D-52 item 4), see [`login_start`].
    Login,
}

/// Reads the arguments (without the program name). Anything but no argument, `--no-portal`, `--render <slot>` and, on
/// macOS, `--login` is an error, so a typo in a spawn argument cannot silently start a service instead of a renderer.
/// The elevated verbs run in `sucrose-elevate.exe`, never here (D-054): `--elevated` is an unknown argument of the
/// service.
fn parse_mode(args: &[String]) -> Result<Mode, String> {
    // The one OS whose login item starts `sucrose --login` is the one whose off entries stay.
    parse_mode_on(args, OFF_ENTRY_STAYS)
}

/// [`parse_mode`] for an OS that is macOS or is not.
fn parse_mode_on(args: &[String], macos: bool) -> Result<Mode, String> {
    match args {
        [] => Ok(Mode::Service { open_portal: true }),
        [flag] if flag == "--no-portal" => Ok(Mode::Service { open_portal: false }),
        [flag] if macos && flag == LOGIN_FLAG => Ok(Mode::Login),
        // The service a login start makes: the normal one, which reads the word itself (D-079).
        [flag] if macos && flag == FROM_LOGIN_FLAG => Ok(Mode::Service { open_portal: true }),
        [flag, slot] if flag == "--render" => slot
            .parse()
            .map(Mode::Render)
            .map_err(|_| "the renderer slot must be a number from 0 to 255".to_owned()),
        _ => Err(format!(
            "unknown arguments ({} given); use no argument, --no-portal or --render <slot>",
            args.len()
        )),
    }
}

/// The exit code for a command line that cannot be understood.
const EXIT_USAGE: u8 = 64;

/// How long a login start keeps its connection to a running service open: the service takes the connection and checks
/// who is at the other end while that end is still there.
const LOGIN_HOLD: Duration = Duration::from_millis(200);

/// What a login start came to.
#[derive(Debug)]
enum LoginStart {
    /// Sucrose runs already: nothing is started and no Portal is asked for.
    AlreadyRunning,
    /// Sucrose was started.
    Started,
    /// Sucrose could not be started.
    Failed(io::Error),
}

/// The decision of a login start: `answers` says whether a service answers at the endpoint, and only when none does,
/// `spawn` starts one.
fn login_with(answers: impl FnOnce() -> bool, spawn: impl FnOnce() -> io::Result<()>) -> LoginStart {
    if answers() {
        LoginStart::AlreadyRunning
    } else {
        match spawn() {
            Ok(()) => LoginStart::Started,
            Err(error) => LoginStart::Failed(error),
        }
    }
}

/// Whether the service of this user answers a connection, and tells it that the start entry ran (D-079). Nothing is
/// asked of it: a second `sucrose` would open the Portal, which a login start never does.
fn service_answers() -> bool {
    let connected = sucrose_ipc::service_endpoint().and_then(|endpoint| sucrose_ipc::connect(&endpoint.name));
    match connected {
        Ok(mut connection) => {
            if let Err(error) = connection.send(&ToService::Launch(Launch::LoginStart)) {
                tracing::debug!(%error, "the service was not told of the login start");
            }
            thread::sleep(LOGIN_HOLD);
            drop(connection);
            true
        }
        Err(error) => {
            tracing::debug!(%error, "no service answers");
            false
        }
    }
}

/// Starts this program as the normal Sucrose in a session of its own, so it stays when this start and its launchd job
/// end. Its one argument says that a login start made it.
fn start_sucrose() -> io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg(FROM_LOGIN_FLAG)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    sucrose_platform::spawn_detached(&mut command).map(|_| ())
}

/// `sucrose --login`: launchd runs it at login and at the moment the login item is registered. It starts Sucrose when
/// none runs, and ends; it is never the service itself, so turning startup off never ends a running Sucrose.
fn login_start() -> ExitCode {
    match login_with(service_answers, start_sucrose) {
        LoginStart::AlreadyRunning => {
            tracing::info!("Sucrose already runs, the login start ends");
            ExitCode::SUCCESS
        }
        LoginStart::Started => {
            tracing::info!("Sucrose was started, the login start ends");
            ExitCode::SUCCESS
        }
        LoginStart::Failed(error) => {
            tracing::error!(%error, "the login start could not start Sucrose");
            ExitCode::FAILURE
        }
    }
}

fn main() -> anyhow::Result<ExitCode> {
    // First of all: a CEF subprocess (`--type=...`) never reaches the log, the single-instance check or the parser.
    if let Some(code) = sucrose_engine_cef::run_if_subprocess() {
        return Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_mode(&args) {
        Ok(Mode::Render(slot)) => {
            let _log = sucrose_log::init(&format!("Renderer-{slot}"))?;
            crash::install(AppKind::Renderer);
            render::run(slot)
        }
        Ok(Mode::Login) => {
            let _log = sucrose_log::init("Service")?;
            Ok(login_start())
        }
        Ok(Mode::Service { open_portal }) => {
            let _log = sucrose_log::init("Service")?;
            crash::install(AppKind::Service);
            tracing::info!(open_portal, pid = std::process::id(), "the service is starting");
            service::run(open_portal).map(|()| ExitCode::SUCCESS)
        }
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
    fn login_is_an_argument_on_macos_only() {
        assert_eq!(parse_mode_on(&args(&["--login"]), true), Ok(Mode::Login));
        assert!(parse_mode_on(&args(&["--login"]), false).is_err());
        for bad in [
            &["--login", "x"][..],
            &["--login", "--login"],
            &["--no-portal", "--login"],
        ] {
            assert!(parse_mode_on(&args(bad), true).is_err(), "{bad:?}");
        }
        assert_eq!(parse_mode(&args(&["--login"])).is_ok(), cfg!(target_os = "macos"));
        // What the login start starts is the service, on the one OS that has a login start.
        assert_eq!(
            parse_mode_on(&args(&["--from-login"]), true),
            Ok(Mode::Service { open_portal: true })
        );
        assert!(parse_mode_on(&args(&["--from-login"]), false).is_err());
        // The other command lines read the same on every OS.
        for macos in [false, true] {
            assert_eq!(
                parse_mode_on(&args(&[]), macos),
                Ok(Mode::Service { open_portal: true })
            );
            assert_eq!(parse_mode_on(&args(&["--render", "1"]), macos), Ok(Mode::Render(1)));
        }
        // The login item inside the app passes this very word.
        assert!(
            sucrose_platform::autostart::bundled_agent_plist("x").contains(&format!("<string>{LOGIN_FLAG}</string>"))
        );
    }

    #[test]
    fn a_login_start_with_a_running_service_ends_quietly() {
        let mut spawned = 0;
        let mut start = |answers: bool, fails: bool| {
            login_with(
                || answers,
                || {
                    spawned += 1;
                    if fails {
                        Err(io::Error::from(io::ErrorKind::NotFound))
                    } else {
                        Ok(())
                    }
                },
            )
        };

        assert!(matches!(start(true, false), LoginStart::AlreadyRunning));
        assert!(matches!(start(true, true), LoginStart::AlreadyRunning));
        assert!(matches!(start(false, false), LoginStart::Started));
        assert!(matches!(start(false, true), LoginStart::Failed(_)));
        assert_eq!(spawned, 2, "nothing is started while a service answers");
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
        for ours in [&[][..], &["--no-portal"], &["--render", "2"], &["--login"]] {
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
    fn elevated_is_not_an_argument_of_the_service_any_more() {
        for bad in [
            &["--elevated", "userinit-add"][..],
            &["--elevated", "userinit-remove"],
            &["--elevated"],
            &["--no-portal", "--elevated", "userinit-add"],
        ] {
            assert!(parse_mode(&args(bad)).is_err(), "{bad:?}");
        }
        let source = include_str!("main.rs");
        let code = &source[..source.find("mod tests {").expect("the tests module")];
        assert!(code.contains("fn main()"), "the cut must hold all of main's code");
        assert!(
            !code.contains("run_verb"),
            "the elevated verbs run in sucrose-elevate.exe only (D-054)"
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
