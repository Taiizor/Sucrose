//! `cargo xtask lockscreen`: the development client of the lock screen on the production path (05-113, DESK-10).
//!
//! `apply` serves a medium to the real elevated helper over the one-shot pipe (`sucrose_platform::lock_screen::serve_medium`) and
//! runs `lock-apply` through the OS's UAC prompt, `remove` runs `lock-remove`, and `status` only reads: the provider keys, the
//! install folder, `Config.json`, `Status.json`, the end of the log and the capability rule for this build.
//!
//! It adds no privileged path of its own: it uses the helper, the verbs and the pipe of the product. It is never run by a test, by
//! `cargo xtask ci` or by CI (the tests call the argument parser, [`header_for`] and the text formatters only), and it is never
//! packaged. The Windows Sandbox trials (05-114, 05-122) run it inside the Sandbox.

use std::{
    fs::{self, File},
    io::Read as _,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    sync::atomic::{AtomicBool, Ordering},
};

use sha2::{Digest, Sha256};
use sucrose_core::lock_screen::{
    CONFIG_FILE, DLL_FILE, Fit, INSTALL_FOLDERS, LOG_FILE, LOGS_FOLDER, LockConfig, LockStatus, MAX_MEDIUM_BYTES,
    MediumHeader, MediumKind, PROVIDER_CLSID, STATUS_FILE, encode_header, live_support,
};
use sucrose_platform::{
    ElevateError, ElevatedVerb,
    lock_screen::{MediumServer, ServeOutcome, provider_list_key, serve_medium},
    os_build, run_elevated_at,
};

const USAGE: &str = "usage: cargo xtask lockscreen <verb>

verbs:
  apply   --helper <sucrose-elevate.exe> --medium <file> --theme <key> --fit <cover|fill|fit|center> [--unmute] [--sync]
          serve the medium to the helper and run lock-apply (the OS's UAC prompt appears)
  remove  --helper <sucrose-elevate.exe>
          run lock-remove (the OS's UAC prompt appears)
  status  read only: the provider keys, the install folder, Config.json, Status.json, the log's end and the capability rule
";

/// How many lines of the log `status` prints.
const LOG_LINES: usize = 20;

/// The arguments of `apply`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyArgs {
    /// The elevated helper to run.
    pub helper: PathBuf,
    /// The medium file to serve.
    pub medium: PathBuf,
    /// The library folder name of the theme (data only).
    pub theme: String,
    /// How the medium scales.
    pub fit: Fit,
    /// True when the sound is off (the default; `--unmute` turns it on).
    pub muted: bool,
    /// True when the lock screen follows the desktop's wallpaper changes (`--sync`).
    pub sync: bool,
}

/// The value of `flag` in `args`; `None` when the flag is absent, an error when it has no value.
fn value_of(args: &[String], flag: &str) -> Result<Option<String>, String> {
    let Some(at) = args.iter().position(|arg| arg == flag) else {
        return Ok(None);
    };
    args.get(at + 1)
        .filter(|value| !value.starts_with("--"))
        .cloned()
        .map(Some)
        .ok_or_else(|| format!("{flag} needs a value"))
}

/// Refuses any flag that is not in `known` (a typo must not silently change what is applied).
fn refuse_unknown(args: &[String], values: &[&str], switches: &[&str]) -> Result<(), String> {
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if values.contains(&arg) {
            index += 2;
        } else if switches.contains(&arg) {
            index += 1;
        } else {
            return Err(format!("unknown argument {arg}"));
        }
    }
    Ok(())
}

fn required(args: &[String], flag: &str) -> Result<String, String> {
    value_of(args, flag)?.ok_or_else(|| format!("{flag} is required"))
}

/// The fit named by `text`: one of the four modes (any case); anything else is refused, never turned into the default.
fn parse_fit(text: &str) -> Result<Fit, String> {
    Fit::ALL
        .into_iter()
        .find(|fit| fit.as_str().eq_ignore_ascii_case(text))
        .ok_or_else(|| format!("--fit {text} is not one of cover, fill, fit, center"))
}

/// Reads the arguments of `apply`.
///
/// # Errors
/// A missing or unknown argument, or a fit that is not one of the four modes.
pub fn parse_apply(args: &[String]) -> Result<ApplyArgs, String> {
    refuse_unknown(
        args,
        &["--helper", "--medium", "--theme", "--fit"],
        &["--unmute", "--sync"],
    )?;
    Ok(ApplyArgs {
        helper: PathBuf::from(required(args, "--helper")?),
        medium: PathBuf::from(required(args, "--medium")?),
        theme: required(args, "--theme")?,
        fit: parse_fit(&required(args, "--fit")?)?,
        muted: !args.iter().any(|arg| arg == "--unmute"),
        sync: args.iter().any(|arg| arg == "--sync"),
    })
}

/// The helper of `remove`.
fn parse_remove(args: &[String]) -> Result<PathBuf, String> {
    refuse_unknown(args, &["--helper"], &[])?;
    Ok(PathBuf::from(required(args, "--helper")?))
}

/// The header the helper receives before the medium: the kind from the extension (a gif is a Gif, the other legacy media
/// extensions are Video, anything else is refused), the size and the SHA-256 of the file, and the settings.
///
/// # Errors
/// The file cannot be read, is empty or over the cap, has an extension that is not a medium's, or the theme key cannot be framed.
pub fn header_for(medium: &Path, theme: &str, fit: Fit, muted: bool, sync: bool) -> Result<MediumHeader, String> {
    let extension = medium
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = MediumKind::for_extension(&extension)
        .ok_or_else(|| format!("{} is not a medium (its extension is {extension:?})", medium.display()))?;
    let mut file = File::open(medium).map_err(|error| format!("cannot open {}: {error}", medium.display()))?;
    let mut hasher = Sha256::new();
    let mut size = 0_u64;
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot read {}: {error}", medium.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
        if size > MAX_MEDIUM_BYTES {
            return Err(format!("{} is larger than {MAX_MEDIUM_BYTES} bytes", medium.display()));
        }
    }
    if size == 0 {
        return Err(format!("{} is empty", medium.display()));
    }
    let sha256: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    let header = MediumHeader {
        kind,
        extension,
        size,
        sha256,
        theme: theme.to_owned(),
        fit,
        muted,
        sync,
    };
    // The framing refuses a theme key that cannot be sent; find out before the UAC prompt, not after it.
    encode_header(&header).map_err(|error| format!("the header cannot be framed: {error}"))?;
    Ok(header)
}

/// The one result line of a verb.
fn result_line(verb: &str, outcome: &Result<(), String>) -> String {
    match outcome {
        Ok(()) => format!("lockscreen {verb}: done"),
        Err(reason) if reason == REFUSED => format!("lockscreen {verb}: refused"),
        Err(reason) => format!("lockscreen {verb}: failed ({reason})"),
    }
}

/// The reason text that stands for a refused prompt (the result line says `refused`, not `failed`).
const REFUSED: &str = "refused";

fn elevate_outcome(result: Result<(), ElevateError>) -> Result<(), String> {
    match result {
        Ok(()) => Ok(()),
        Err(ElevateError::UacRefused | ElevateError::Refused) => Err(REFUSED.to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// Serves the medium of `args` and runs `lock-apply`.
fn apply(args: &ApplyArgs) -> Result<(), String> {
    let header = header_for(&args.medium, &args.theme, args.fit, args.muted, args.sync)?;
    let server = MediumServer::for_this_session(args.medium.clone(), header, &args.helper);
    let cancel = AtomicBool::new(false);
    let (elevated, served) = std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve_medium(&server, &cancel, &mut || {}));
        // The helper waits for the pipe up to 30 s, so the order of the two does not matter.
        let elevated = run_elevated_at(&args.helper, ElevatedVerb::LockApply);
        cancel.store(true, Ordering::SeqCst);
        (elevated, serving.join())
    });
    let served = served.map_err(|_| "the medium server stopped unexpectedly".to_owned())?;
    elevate_outcome(elevated)?;
    match served {
        Ok(ServeOutcome::Sent { .. }) => Ok(()),
        Ok(ServeOutcome::Cancelled) => Err("the helper ended without receiving the medium".to_owned()),
        Ok(ServeOutcome::ClientRefused) => Err("a client that is not the helper connected to the pipe".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

/// The one line that names the provider: absent, or present with the DLL its key names.
#[must_use]
pub fn provider_line(clsid: &str, dll: Option<&str>, listed: bool) -> String {
    match (dll, listed) {
        (Some(dll), _) => format!("provider {clsid}: present ({dll})"),
        (None, true) => format!("provider {clsid}: present (listed, no DLL named)"),
        (None, false) => format!("provider {clsid}: absent"),
    }
}

/// The last `count` lines of `text`.
fn last_lines(text: &str, count: usize) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].to_vec()
}

/// The text after `REG_SZ` of a `reg query` output.
fn reg_sz(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let (_, value) = line.split_once("REG_SZ")?;
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

/// The number after `REG_DWORD` of a `reg query` output (written as `0x...`).
fn reg_dword(output: &str) -> Option<u32> {
    output.lines().find_map(|line| {
        let (_, value) = line.split_once("REG_DWORD")?;
        u32::from_str_radix(value.trim().trim_start_matches("0x"), 16).ok()
    })
}

/// `reg.exe query` (read only; the 64-bit view): its output, or `None` when the key or value is not there.
fn reg_query(key: &str, value: Option<&str>) -> Option<String> {
    let mut command = Command::new("reg.exe");
    command.args(["query", key]);
    match value {
        Some("") => command.arg("/ve"),
        Some(name) => command.args(["/v", name]),
        None => &mut command,
    };
    let output = command.arg("/reg:64").output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The install folder of the lock screen: `%ProgramFiles%\Sucrose\LockScreen` (the 64-bit Program Files).
fn install_folder() -> Option<PathBuf> {
    let program_files = std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles"))?;
    Some(
        INSTALL_FOLDERS
            .iter()
            .fold(PathBuf::from(program_files), |path, part| path.join(part)),
    )
}

/// What a file of the install folder says, read only: `None` when it is not there.
fn read_text(folder: &Path, relative: &[&str]) -> Option<String> {
    let path = relative.iter().fold(folder.to_path_buf(), |path, part| path.join(part));
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Prints what the lock screen looks like on this machine. Writes nothing.
fn status() {
    let inproc = format!(r"HKLM\{}", sucrose_platform::lock_screen::inproc_key());
    let dll = reg_query(&inproc, Some("")).and_then(|output| reg_sz(&output));
    let list_key = format!(r"HKLM\{}", provider_list_key());
    let listed = reg_query(&list_key, None).is_some();
    println!("{}", provider_line(PROVIDER_CLSID, dll.as_deref(), listed));
    println!("provider list key: {}", if listed { "present" } else { "absent" });
    let Some(folder) = install_folder() else {
        println!("folder: the Program Files folder is not named by the environment");
        return;
    };
    println!(
        "folder {}: {}",
        folder.display(),
        if folder.is_dir() { "present" } else { "absent" }
    );
    match read_text(&folder, &[CONFIG_FILE]) {
        None => println!("{CONFIG_FILE}: absent"),
        Some(text) => match LockConfig::parse(&text) {
            Ok(config) => println!(
                "{CONFIG_FILE}: enabled={} kind={:?} fit={} muted={} sync={} size={} sha256={}",
                config.enabled,
                config.kind,
                config.fit.as_str(),
                config.muted,
                config.sync,
                config.size,
                config.sha256
            ),
            Err(error) => println!("{CONFIG_FILE}: unreadable ({error})"),
        },
    }
    let state = read_text(&folder, &[STATUS_FILE]).and_then(|text| serde_json::from_str::<LockStatus>(&text).ok());
    match &state {
        None => println!("{STATUS_FILE}: absent or empty"),
        Some(state) => println!(
            "{STATUS_FILE}: build={} ubr={} elements={:?} decoder={:?} end={:?}",
            state.build, state.ubr, state.elements, state.decoder, state.end
        ),
    }
    match read_text(&folder, &[LOGS_FOLDER, LOG_FILE]) {
        None => println!("log: absent"),
        Some(text) => {
            println!("log: last {LOG_LINES} lines");
            for line in last_lines(&text, LOG_LINES) {
                println!("  {line}");
            }
        }
    }
    let ubr = reg_query(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", Some("UBR"))
        .and_then(|output| reg_dword(&output))
        .unwrap_or(0);
    let build = os_build();
    // The platform reports live playback for the 64-bit Windows packages; the capability rule never fakes it elsewhere.
    let platform_live = cfg!(all(windows, not(target_arch = "x86")));
    println!(
        "live_support: {:?} (build {build}, ubr {ubr}, library {DLL_FILE})",
        live_support(platform_live, state.as_ref(), build, ubr)
    );
}

/// Runs the `lockscreen` task.
pub fn run(args: &[String]) -> ExitCode {
    if !cfg!(windows) {
        eprintln!("lockscreen needs Windows");
        return ExitCode::FAILURE;
    }
    let (verb, rest) = args
        .split_first()
        .map_or(("", &[][..]), |(verb, rest)| (verb.as_str(), rest));
    let outcome = match verb {
        "apply" => parse_apply(rest).and_then(|parsed| apply(&parsed)),
        "remove" => {
            parse_remove(rest).and_then(|helper| elevate_outcome(run_elevated_at(&helper, ElevatedVerb::LockRemove)))
        }
        "status" => {
            if let Err(error) = refuse_unknown(rest, &[], &[]) {
                eprintln!("lockscreen status: failed ({error})");
                return ExitCode::FAILURE;
            }
            status();
            Ok(())
        }
        _ => {
            eprint!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let line = result_line(verb, &outcome);
    if outcome.is_ok() {
        println!("{line}");
        ExitCode::SUCCESS
    } else {
        eprintln!("{line}");
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder of this process under target/, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = crate::target_dir()
                .join("xtask-scratch")
                .join(format!("lockscreen-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|text| (*text).to_owned()).collect()
    }

    #[test]
    fn the_status_names_the_provider_absent_or_present_in_one_line() {
        let absent = provider_line(PROVIDER_CLSID, None, false);
        assert_eq!(absent, "provider {EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}: absent");
        let present = provider_line(
            PROVIDER_CLSID,
            Some(r"C:\Program Files\Sucrose\LockScreen\sucrose_lockscreen.dll"),
            true,
        );
        assert_eq!(
            present,
            r"provider {EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}: present (C:\Program Files\Sucrose\LockScreen\sucrose_lockscreen.dll)"
        );
        let listed_only = provider_line(PROVIDER_CLSID, None, true);
        assert!(listed_only.contains(": present ("), "{listed_only}");
        for line in [&absent, &present, &listed_only] {
            assert!(!line.contains('\n'), "one line: {line}");
        }
        // The reg.exe readers the status uses.
        let output = "\nHKEY_LOCAL_MACHINE\\X\\InprocServer32\n    (Default)    REG_SZ    C:\\a b\\x.dll\n";
        assert_eq!(reg_sz(output).as_deref(), Some(r"C:\a b\x.dll"));
        assert_eq!(reg_dword("    UBR    REG_DWORD    0x1a2b\n"), Some(0x1a2b));
        assert_eq!(reg_dword("nothing"), None);
        assert_eq!(last_lines("a\nb\nc", 2), ["b", "c"]);
        assert_eq!(last_lines("a", 20), ["a"]);
    }

    #[test]
    fn the_apply_arguments_parse_and_a_bad_fit_is_refused() {
        let parsed = parse_apply(&words(&[
            "--helper",
            "h.exe",
            "--medium",
            "m.mp4",
            "--theme",
            "Theme One",
            "--fit",
            "Fill",
            "--unmute",
            "--sync",
        ]))
        .expect("a complete command");
        assert_eq!(
            parsed,
            ApplyArgs {
                helper: PathBuf::from("h.exe"),
                medium: PathBuf::from("m.mp4"),
                theme: "Theme One".to_owned(),
                fit: Fit::Fill,
                muted: false,
                sync: true,
            }
        );
        let plain = parse_apply(&words(&[
            "--helper", "h.exe", "--medium", "m.gif", "--theme", "t", "--fit", "center",
        ]))
        .expect("the switches are optional");
        assert!(plain.muted && !plain.sync, "muted and not synced by default");
        assert_eq!(plain.fit, Fit::Center);

        let base = ["--helper", "h.exe", "--medium", "m.mp4", "--theme", "t"];
        let with = |extra: &[&str]| {
            let mut all = words(&base);
            all.extend(words(extra));
            parse_apply(&all)
        };
        assert!(
            with(&["--fit", "stretch"])
                .expect_err("a fit outside the four")
                .contains("--fit")
        );
        assert!(with(&[]).expect_err("the fit is required").contains("--fit"));
        assert!(
            with(&["--fit", "cover", "--bogus"]).is_err(),
            "an unknown flag is refused"
        );
        assert!(with(&["--fit"]).is_err(), "a flag without a value is refused");
        assert!(parse_apply(&words(&["--medium", "m.mp4", "--theme", "t", "--fit", "fit"])).is_err());
        assert_eq!(parse_remove(&words(&["--helper", "h.exe"])), Ok(PathBuf::from("h.exe")));
        assert!(parse_remove(&words(&["--helper", "h.exe", "--medium", "x"])).is_err());
    }

    #[test]
    fn the_header_names_the_kind_by_extension_and_the_size() {
        let scratch = Scratch::new("header");
        let write = |name: &str, bytes: &[u8]| {
            let path = scratch.0.join(name);
            fs::write(&path, bytes).expect("write a medium");
            path
        };
        let gif = write("anim.GIF", b"abc");
        let header = header_for(&gif, "Theme One", Fit::Fit, true, false).expect("a gif");
        assert_eq!(header.kind, MediumKind::Gif);
        assert_eq!((header.extension.as_str(), header.size), ("gif", 3));
        assert_eq!(
            header.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "the SHA-256 of the bytes"
        );
        assert_eq!(header.theme, "Theme One");
        assert_eq!((header.fit, header.muted, header.sync), (Fit::Fit, true, false));

        for (name, kind) in [
            ("a.mp4", MediumKind::Video),
            ("b.mkv", MediumKind::Video),
            ("c.wmv", MediumKind::Video),
        ] {
            let header = header_for(&write(name, b"12345"), "t", Fit::Cover, false, true).expect("a video");
            assert_eq!(
                (header.kind, header.size, header.muted, header.sync),
                (kind, 5, false, true),
                "{name}"
            );
        }
        assert!(
            header_for(&write("notes.txt", b"x"), "t", Fit::Cover, true, false).is_err(),
            "not a medium"
        );
        assert!(
            header_for(&write("none", b"x"), "t", Fit::Cover, true, false).is_err(),
            "no extension"
        );
        assert!(
            header_for(&write("empty.mp4", b""), "t", Fit::Cover, true, false).is_err(),
            "empty"
        );
        assert!(header_for(&scratch.0.join("missing.mp4"), "t", Fit::Cover, true, false).is_err());
        assert!(
            header_for(&gif, "bad\ntheme", Fit::Cover, true, false).is_err(),
            "a theme key with a control character cannot be framed"
        );
        assert!(
            header_for(&gif, "", Fit::Cover, true, false).is_err(),
            "an empty theme key"
        );
    }

    #[test]
    fn the_result_line_is_done_refused_or_failed() {
        assert_eq!(result_line("apply", &Ok(())), "lockscreen apply: done");
        assert_eq!(
            result_line("remove", &elevate_outcome(Err(ElevateError::UacRefused))),
            "lockscreen remove: refused"
        );
        assert_eq!(
            result_line(
                "apply",
                &elevate_outcome(Err(ElevateError::Failed("a file step failed".to_owned())))
            ),
            "lockscreen apply: failed (the elevated step failed: a file step failed)"
        );
    }
}
