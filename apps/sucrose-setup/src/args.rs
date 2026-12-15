//! The command line of the setup (D-06): the legacy silent flags and `--update`.

/// The flags that ask for a silent install, compared without regard to letter case.
const SILENT_FLAGS: [&str; 4] = ["-s", "/s", "-silent", "/silent"];
/// The flag the updater of the Rust app passes (05-82).
const UPDATE_FLAG: &str = "--update";

/// What the command line asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Args {
    /// Install without a window (`-s`, `/s`, `-silent`, `/silent`).
    pub silent: bool,
    /// The run was started by the updater of the Rust app (`--update`).
    pub update: bool,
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
        } else {
            return Err(ArgsError(arg.clone()));
        }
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
                    update: false
                },
                "{flag}"
            );
        }
        assert_eq!(
            parsed(&["--update", "-silent"]).expect("update"),
            Args {
                silent: true,
                update: true
            }
        );
        assert_eq!(
            parsed(&["--update"]).expect("update"),
            Args {
                silent: false,
                update: true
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
}
