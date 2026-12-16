//! The elevated helper of Priority startup (D-36, D-053, D-054): `sucrose-elevate.exe --elevated <verb>`.
//!
//! The service starts it through the OS's own elevation prompt (`Platform::run_elevated`). It does one verb of the closed
//! set on the machine-wide Userinit value and ends with the exit code of `sucrose_platform::userinit`. It takes no path from its
//! command line, opens no window, writes no log and reads neither the settings nor the data folder: it holds rights the
//! service does not. Only `lock-apply` opens one pipe, to receive the medium the service serves (D-069); the lock screen verbs
//! `lock-apply`, `lock-remove` and `lock-refresh` join the closed set and take no argument either. Its import table holds only KnownDLLs and API sets (`cargo xtask check-imports`).

use std::process::ExitCode;

use sucrose_platform::ElevatedVerb;

/// The exit code for a command line that cannot be understood (the service's value too).
const EXIT_USAGE: u8 = 64;

/// The verb of `--elevated <verb>`; anything else (no argument, a path, a misspelt verb, an extra argument) is not a verb.
fn parse_args(args: &[String]) -> Option<ElevatedVerb> {
    match args {
        [flag, verb] if flag == "--elevated" => ElevatedVerb::parse(verb),
        _ => None,
    }
}

fn main() -> ExitCode {
    // A non-Unicode argument becomes U+FFFD text, which is never a verb, so it ends as a usage error.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match parse_args(&args) {
        Some(verb) => ExitCode::from(sucrose_platform::run_verb(verb)),
        None => ExitCode::from(EXIT_USAGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn the_helper_takes_only_a_closed_verb() {
        assert_eq!(
            parse_args(&args(&["--elevated", "userinit-add"])),
            Some(ElevatedVerb::UserinitAdd)
        );
        assert_eq!(
            parse_args(&args(&["--elevated", "userinit-remove"])),
            Some(ElevatedVerb::UserinitRemove)
        );
        assert_eq!(
            parse_args(&args(&["--elevated", "userinit-replace-legacy"])),
            Some(ElevatedVerb::UserinitReplaceLegacy)
        );
        assert_eq!(
            parse_args(&args(&["--elevated", "power-override-add"])),
            Some(ElevatedVerb::PowerOverrideAdd)
        );
        assert_eq!(
            parse_args(&args(&["--elevated", "power-override-remove"])),
            Some(ElevatedVerb::PowerOverrideRemove)
        );
        assert_eq!(
            parse_args(&args(&["--elevated", "uninstall-machine"])),
            Some(ElevatedVerb::UninstallMachine)
        );
        for bad in [
            &["--elevated", "uninstall-machine", "sucrose.exe"][..],
            &["--elevated", "uninstall-machine=sucrose.exe"],
            &["--elevated", "UNINSTALL-MACHINE"],
            &["--elevated", "power-override-add", "sucrose.exe"],
            &["--elevated", "power-override-add=sucrose.exe"],
            &["--elevated", "power-override"],
            &[][..],
            &["--elevated"],
            &[r"C:\x"],
            &["--elevated", r"C:\x"],
            &["--elevated", "userinit-ad"],
            &["--elevated", "USERINIT-ADD"],
            &["--elevated", "userinit-add", "extra"],
            &["--elevated", "userinit-add", r"C:\x"],
            &["--elevated", "userinit-replace-legacy", r"C:\x"],
            &["--elevated", "USERINIT-REPLACE-LEGACY"],
            &["--render", "1"],
            &["userinit-add"],
        ] {
            assert_eq!(parse_args(&args(bad)), None, "{bad:?}");
        }
    }

    #[test]
    fn the_lock_verbs_reach_the_helper_and_take_no_argument() {
        for (arg, verb) in [
            ("lock-apply", ElevatedVerb::LockApply),
            ("lock-remove", ElevatedVerb::LockRemove),
            ("lock-refresh", ElevatedVerb::LockRefresh),
        ] {
            assert_eq!(parse_args(&args(&["--elevated", arg])), Some(verb));
            for bad in [
                vec!["--elevated", arg, r"C:\x"],
                vec!["--elevated", arg, "medium.mp4"],
                vec!["--elevated", &format!("{arg}=x")],
                vec!["--elevated", &arg.to_uppercase()],
                vec![arg],
            ] {
                assert_eq!(parse_args(&args(&bad)), None, "{bad:?}");
            }
        }
        assert_eq!(parse_args(&args(&["--elevated", r"lock-apply C:\x"])), None);
        assert_eq!(parse_args(&args(&["--elevated", "lock"])), None);
    }

    #[test]
    fn the_helper_has_no_log_window_or_settings_call() {
        let source = include_str!("main.rs");
        let code = &source[..source.find("#[cfg(test)]").expect("the tests module")];
        for name in [
            "tracing",
            "sucrose_log",
            "sucrose_config",
            "sucrose_core",
            "open_window",
            "CreateWindow",
        ] {
            assert!(!code.contains(name), "the helper must not use {name}");
        }
    }
}
