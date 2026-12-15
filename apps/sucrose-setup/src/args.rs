//! The command line of the setup (D-06): the legacy silent flags, `--update`, `--no-focus` (the window opens without taking the focus),
//! and the uninstall mode `--uninstall` (with `-s` the quiet form) that the uninstaller's temporary copy gets `--relaunched` for.

/// The flags that ask for a silent install, compared without regard to letter case.
const SILENT_FLAGS: [&str; 4] = ["-s", "/s", "-silent", "/silent"];
/// The flag the updater of the Rust app passes (05-82).
const UPDATE_FLAG: &str = "--update";
/// The flag that opens the window without taking the focus, for automated checks (like the Portal's).
const NO_FOCUS_FLAG: &str = "--no-focus";
/// The flag of the uninstall mode: the target of both uninstall strings of the Apps and features entry (05-90).
const UNINSTALL_FLAG: &str = "--uninstall";
/// The flag the first run of an uninstall passes to its temporary copy.
const RELAUNCHED_FLAG: &str = "--relaunched";

/// What the command line asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Args {
    /// Install without a window (`-s`, `/s`, `-silent`, `/silent`).
    pub silent: bool,
    /// The run was started by the updater of the Rust app (`--update`).
    pub update: bool,
    /// Open the window without taking the focus (`--no-focus`).
    pub no_focus: bool,
    /// Uninstall instead of install (`--uninstall`, the target of the Uninstall entry's strings; with `-s` the quiet form).
    pub uninstall: bool,
    /// The uninstall runs from the temporary copy the first run made (`--relaunched`).
    pub relaunched: bool,
}

/// A command line the setup does not understand.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("unknown argument {0:?}")]
pub struct ArgsError(pub String);

/// Reads the arguments after the program name.
///
/// # Errors
/// The first argument that is none of the flags.
pub fn parse(args: &[String]) -> Result<Args, ArgsError> {
    let mut parsed = Args::default();
    for arg in args {
        if SILENT_FLAGS.iter().any(|flag| arg.eq_ignore_ascii_case(flag)) {
            parsed.silent = true;
        } else if arg == UPDATE_FLAG {
            parsed.update = true;
        } else if arg == NO_FOCUS_FLAG {
            parsed.no_focus = true;
        } else if arg == UNINSTALL_FLAG {
            parsed.uninstall = true;
        } else if arg == RELAUNCHED_FLAG {
            parsed.relaunched = true;
        } else {
            return Err(ArgsError(arg.clone()));
        }
    }
    // The copy of an uninstall is not a mode of its own, and an update never uninstalls.
    if parsed.relaunched && !parsed.uninstall {
        return Err(ArgsError(RELAUNCHED_FLAG.to_owned()));
    }
    if parsed.uninstall && parsed.update {
        return Err(ArgsError(UPDATE_FLAG.to_owned()));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(list: &[&str]) -> Result<Args, ArgsError> {
        let list: Vec<String> = list.iter().map(|arg| (*arg).to_owned()).collect();
        parse(&list)
    }

    #[test]
    fn the_four_silent_flags_and_update_are_understood() {
        for flag in ["-s", "/s", "-silent", "/silent", "-S", "/SILENT"] {
            assert_eq!(
                parsed(&[flag]).expect(flag),
                Args {
                    silent: true,
                    ..Args::default()
                },
                "{flag}"
            );
        }
        assert_eq!(
            parsed(&["--update", "-silent"]).expect("update"),
            Args {
                silent: true,
                update: true,
                ..Args::default()
            }
        );
        assert_eq!(
            parsed(&["--update"]).expect("update"),
            Args {
                update: true,
                ..Args::default()
            }
        );
        assert_eq!(
            parsed(&["--no-focus"]).expect("no focus"),
            Args {
                no_focus: true,
                ..Args::default()
            }
        );
        assert_eq!(parsed(&[]).expect("none"), Args::default());
        for bad in [
            &["--silent"][..],
            &["-x"],
            &["-s", "extra"],
            &["/q"],
            &["install"],
            &[""],
        ] {
            assert!(parsed(bad).is_err(), "{bad:?} is a usage error");
        }
    }

    #[test]
    fn uninstall_quiet_and_relaunched_are_understood() {
        assert_eq!(
            parsed(&["--uninstall"]).expect("uninstall"),
            Args {
                uninstall: true,
                ..Args::default()
            }
        );
        // The quiet uninstall string of the Apps and features entry.
        assert_eq!(
            parsed(&["--uninstall", "-s"]).expect("quiet uninstall"),
            Args {
                uninstall: true,
                silent: true,
                ..Args::default()
            }
        );
        // What the first run passes to its temporary copy.
        assert_eq!(
            parsed(&["--uninstall", "--relaunched", "--no-focus"]).expect("relaunched"),
            Args {
                uninstall: true,
                relaunched: true,
                no_focus: true,
                ..Args::default()
            }
        );
        assert_eq!(
            parsed(&["-s"]).expect("silent"),
            Args {
                silent: true,
                ..Args::default()
            },
            "-s alone is still the silent install"
        );
        for bad in [
            &["--relaunched"][..],
            &["--uninstall", "--update"],
            &["--uninstall", "extra"],
            &["--relaunched", "-s"],
            &["--uninstalll"],
        ] {
            assert!(parsed(bad).is_err(), "{bad:?} is a usage error");
        }
    }
}
