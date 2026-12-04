//! `spike.exe`: the S0 call, the installer and the read-only status of the lock screen spike (DESK-10, D-16).
//!
//! ```text
//! spike.exe status                 read-only: both registrations, the config, the log tail, the current lock screen picture
//! spike.exe s0 <png>               S0: set the lock screen picture through LockScreen.SetImageFileAsync (no admin)
//! spike.exe install                copy the DLL, make the data folder, arm the 30-minute timer, register the spike
//! spike.exe arm                    renew the 30-minute timer
//! spike.exe uninstall [--purge]    unregister, delete the DLL folder (and with --purge the logs and the config)
//! spike.exe clean-legacy           back up and remove the stale legacy provider registration (only if its DLL is missing)
//! ```
//!
//! A command that changes anything needs an elevated terminal and exits with 5 without one; the gate runs before anything
//! is touched. The step-by-step recovery is in 05-19-LOCKSCREEN-RUNBOOK.md next to this file in the package.
//!
//! This is an FFI binary of the exp/ spike (D-011, D-039): it calls Win32 and WinRT directly, each unsafe block says why.

#![warn(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::ffi::c_void;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sucrose_lockscreen_spike::config::{self, DEAD_MAN_SECS, SpikeConfig};
use sucrose_lockscreen_spike::paths::{self, DLL_FILE_NAME};
use sucrose_lockscreen_spike::trust::{self, is_reparse_point};
use sucrose_lockscreen_spike::{SPIKE_CLSID_TEXT, registry};
use windows::Foundation::Uri;
use windows::Storage::StorageFile;
use windows::System::UserProfile::LockScreen;
use windows::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, HMODULE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{HRESULT, HSTRING};

/// The legacy provider's CLSID. Only this file names it, and only for the read-only status and `clean-legacy`.
const LEGACY_CLSID: &str = "{7C4B13B8-439D-4F18-A7F0-18DCEE32A001}";

/// The exit code of a command that needs an elevated terminal and does not have one.
const EXIT_NEEDS_ELEVATION: u8 = 5;

/// The runbook file name in the package.
const RUNBOOK: &str = "05-19-LOCKSCREEN-RUNBOOK.md";

/// A command of `spike.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command_ {
    Status,
    S0,
    Install,
    Arm,
    Uninstall,
    CleanLegacy,
}

impl Command_ {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "status" => Self::Status,
            "s0" => Self::S0,
            "install" => Self::Install,
            "arm" => Self::Arm,
            "uninstall" => Self::Uninstall,
            "clean-legacy" => Self::CleanLegacy,
            _ => return None,
        })
    }

    /// Every command except the read-only `status` and the no-admin `s0` changes the machine.
    fn needs_elevation(self) -> bool {
        !matches!(self, Self::Status | Self::S0)
    }
}

impl fmt::Display for Command_ {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Status => "status",
            Self::S0 => "s0",
            Self::Install => "install",
            Self::Arm => "arm",
            Self::Uninstall => "uninstall",
            Self::CleanLegacy => "clean-legacy",
        })
    }
}

/// The elevation gate: a mutating command without elevation is refused with exit code 5, `status` and `s0` pass.
fn require_elevation(is_elevated: bool, command: Command_) -> Result<(), ExitCode> {
    if command.needs_elevation() && !is_elevated {
        Err(ExitCode::from(EXIT_NEEDS_ELEVATION))
    } else {
        Ok(())
    }
}

/// True when this process runs elevated (the token's TokenIsElevated flag).
fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    // SAFETY: `token` and `elevation` are valid out buffers of the sizes passed; the token handle is closed before return.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast::<c_void>()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().and_then(|text| Command_::parse(text)) else {
        eprint!("{}", usage());
        return ExitCode::from(2);
    };
    if let Err(code) = require_elevation(is_elevated(), command) {
        eprintln!(
            "spike {command}: this command changes the machine and needs an elevated terminal (run as administrator)."
        );
        return code;
    }
    let result = match command {
        Command_::Status => status(),
        Command_::S0 => s0(&args[1..]),
        Command_::Install => install(),
        Command_::Arm => arm(),
        Command_::Uninstall => uninstall(args[1..].iter().any(|arg| arg == "--purge")),
        Command_::CleanLegacy => clean_legacy(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("spike {command}: {message}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> String {
    "usage: spike.exe <command>

  status                 read-only report of the registrations, the config, the log tail and the lock screen picture
  s0 <png>               set the lock screen picture through LockScreen.SetImageFileAsync (no admin; S0)
  install                (elevated) copy the DLL, make the data folder, arm the 30-minute timer, register the spike
  arm                    (elevated) renew the 30-minute timer
  uninstall [--purge]    (elevated) unregister and delete the DLL folder; --purge also deletes the logs and the config
                         (the legacy registration backups stay)
  clean-legacy           (elevated) back up and remove the stale legacy provider registration (only if its DLL file is missing)
"
    .to_owned()
}

/// The runbook path to print: next to this executable.
fn runbook_hint() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(RUNBOOK)))
        .map_or_else(|| RUNBOOK.to_owned(), |path| path.display().to_string())
}

fn init_winrt() {
    // SAFETY: initializes the multithreaded apartment of this thread; a repeated call returns a benign result.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
}

/// The current lock screen picture (the original file), or why it is not available.
fn current_picture() -> String {
    init_winrt();
    match LockScreen::OriginalImageFile().and_then(|uri: Uri| uri.AbsoluteUri()) {
        Ok(text) => text.to_string(),
        Err(error) if error.code().is_ok() => "(none reported: Windows spotlight or no picture is set)".to_owned(),
        Err(error) => format!("(not available: {})", error.message()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// status
// ---------------------------------------------------------------------------------------------------------------

/// What the registry says about one provider CLSID.
struct Registration {
    class_key: bool,
    provider_key: bool,
    inproc: Option<String>,
}

fn read_registration(clsid: &str) -> Registration {
    Registration {
        class_key: registry::key_exists(&registry::class_key(clsid)),
        provider_key: registry::key_exists(&registry::provider_key(clsid)),
        inproc: registry::get_string(&registry::inproc_key(clsid), ""),
    }
}

fn report_registration(label: &str, clsid: &str) -> Registration {
    let registration = read_registration(clsid);
    println!("{label} provider {clsid}");
    println!(
        "  CLSID key:             {}",
        if registration.class_key { "present" } else { "absent" }
    );
    println!(
        "  provider list key:     {}",
        if registration.provider_key { "present" } else { "absent" }
    );
    match &registration.inproc {
        Some(path) => println!(
            "  InprocServer32:        {path} ({})",
            if Path::new(path).exists() {
                "the file exists"
            } else {
                "the file is MISSING"
            }
        ),
        None => println!("  InprocServer32:        (none)"),
    }
    registration
}

fn status() -> Result<(), String> {
    println!("Sucrose lock screen spike: status (read-only)");
    println!("spike CLSID: {SPIKE_CLSID_TEXT}");
    report_registration("spike", SPIKE_CLSID_TEXT);
    let legacy = report_registration("legacy", LEGACY_CLSID);
    if is_stale_legacy(
        &legacy,
        legacy.inproc.as_deref().is_some_and(|path| Path::new(path).exists()),
    ) {
        println!(
            "  -> the legacy registration is STALE (its DLL is gone); clean-legacy would back it up and remove it"
        );
    }
    report_legacy_backups();
    let config_path = paths::config_file();
    match config_path.as_deref().map(config::load) {
        Some(Some(found)) => println!(
            "config: enabled={} valid_until={} armed_now={}",
            found.enabled,
            found.valid_until,
            found.is_armed(config::now())
        ),
        _ => println!("config: absent or unreadable (the DLL is disarmed)"),
    }
    report_protection();
    match paths::log_file().and_then(|path| std::fs::read_to_string(path).ok()) {
        Some(text) => {
            let lines: Vec<&str> = text.lines().collect();
            println!("log tail ({} lines in the file):", lines.len());
            for line in &lines[lines.len().saturating_sub(10)..] {
                println!("  {line}");
            }
        }
        None => println!("log: none"),
    }
    println!("current lock screen picture: {}", current_picture());
    println!("runbook: {}", runbook_hint());
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// s0
// ---------------------------------------------------------------------------------------------------------------

fn s0(args: &[String]) -> Result<(), String> {
    let Some(picture) = args.first() else {
        return Err("usage: spike.exe s0 <png>".to_owned());
    };
    let path = std::fs::canonicalize(picture).map_err(|error| format!("cannot open {picture}: {error}"))?;
    let text = path.to_string_lossy().into_owned();
    let text = text.strip_prefix("\\\\?\\").unwrap_or(&text).to_owned();
    println!(
        "S0: the current lock screen picture is {} (name it for the restore)",
        current_picture()
    );
    init_winrt();
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(text.as_str()))
        .and_then(|operation| operation.join())
        .map_err(|error| format!("cannot open the file as a StorageFile: {error}"))?;
    LockScreen::SetImageFileAsync(&file)
        .and_then(|action| action.join())
        .map_err(|error| format!("SetImageFileAsync failed: {error}"))?;
    println!("S0: SetImageFileAsync completed for {text}");
    println!(
        "S0: lock the session yourself (Win+L), look, unlock, then restore the picture (runbook: {}).",
        runbook_hint()
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// install, arm, uninstall, clean-legacy
// ---------------------------------------------------------------------------------------------------------------

/// SYSTEM, Administrators and Users: the data folder is writable by the first two only (D-17).
const SID_SYSTEM: &str = "*S-1-5-18";
const SID_ADMINISTRATORS: &str = "*S-1-5-32-544";
const SID_USERS: &str = "*S-1-5-32-545";

/// The `icacls` arguments that protect the data folder: no inheritance, SYSTEM and Administrators full control, Users
/// read and execute only.
fn acl_args(dir: &Path) -> Vec<String> {
    vec![
        dir.display().to_string(),
        "/inheritance:r".to_owned(),
        "/grant:r".to_owned(),
        format!("{SID_SYSTEM}:(OI)(CI)F"),
        format!("{SID_ADMINISTRATORS}:(OI)(CI)F"),
        format!("{SID_USERS}:(OI)(CI)RX"),
    ]
}

/// How a folder or file of the data folder stands against the check the DLL makes before every read and write.
fn protection(path: &Path) -> &'static str {
    if !path.exists() && !is_reparse_point(path) {
        "absent"
    } else if trust::path_is_trusted(path) {
        "protected (SYSTEM or Administrators own it, nobody else may change it)"
    } else {
        "NOT protected (the DLL refuses it)"
    }
}

/// The warning for a `%ProgramData%\Sucrose` that existed before the spike and that someone else may change.
const PARENT_WARNING: &str = "warning: it existed before the spike and is not protected: a standard user may rename the spike's folder \
     inside it and put their own in its place; the DLL checks its folders and files before every read and write and stays \
     disarmed and silent when they are not the protected ones";

/// Prints the protection of every folder and file the DLL reads or writes (read-only).
fn report_protection() {
    let (Some(parent), Some(dir), Some(logs), Some(config), Some(log)) = (
        paths::data_parent(),
        paths::data_dir(),
        paths::logs_dir(),
        paths::config_file(),
        paths::log_file(),
    ) else {
        println!("data folder: %ProgramData% does not resolve");
        return;
    };
    println!("data folder check (what the DLL accepts):");
    let parent_state = if parent.exists() && !trust::path_is_trusted(&parent) {
        PARENT_WARNING
    } else {
        protection(&parent)
    };
    println!("  {}: {parent_state}", parent.display());
    for path in [&dir, &logs, &config, &log] {
        println!("  {}: {}", path.display(), protection(path));
    }
}

/// Runs a system tool and returns its output; an error when it fails.
fn run_tool(program: &str, args: &[String]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!("{program} failed ({}): {}", output.status, text.trim()))
    }
}

/// Makes `%ProgramData%\Sucrose\LockScreenSpike` with its protected ACL, the Logs folder and the empty log file, owned by
/// Administrators, and checks them with the DLL's own rule; returns the folder.
fn prepare_data_dir() -> Result<PathBuf, String> {
    let parent = paths::data_parent().ok_or("%ProgramData% does not resolve")?;
    let dir = paths::data_dir().ok_or("%ProgramData% does not resolve")?;
    for path in [&parent, &dir] {
        if is_reparse_point(path) {
            return Err(format!(
                "{} is a junction or symbolic link; refusing to use it",
                path.display()
            ));
        }
    }
    let parent_is_new = !parent.exists();
    if !parent_is_new && !trust::path_is_trusted(&parent) {
        // Re-protecting it would take the rights away from the legacy app's folder inside; the DLL's own check
        // (`trust`) is what stops a swapped data folder.
        println!("{}: {PARENT_WARNING}", parent.display());
    }
    std::fs::create_dir_all(&dir).map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    if parent_is_new {
        // The parent folder is ours: protect it the same way, so nobody else can rename the data folder inside it.
        run_tool("icacls.exe", &acl_args(&parent))?;
    }
    own_by_administrators(&dir, false)?;
    run_tool("icacls.exe", &acl_args(&dir))?;
    let logs = paths::logs_dir().ok_or("%ProgramData% does not resolve")?;
    let log = paths::log_file().ok_or("%ProgramData% does not resolve")?;
    for path in [&logs, &log] {
        if is_reparse_point(path) {
            return Err(format!(
                "{} is a junction or symbolic link; refusing to use it",
                path.display()
            ));
        }
    }
    std::fs::create_dir_all(&logs).map_err(|error| format!("cannot create the Logs folder: {error}"))?;
    // The DLL never creates a file: the log it appends to is made here, empty.
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&log)
        .map_err(|error| format!("cannot create {}: {error}", log.display()))?;
    own_by_administrators(&dir, true)?;
    for path in [&dir, &logs, &log] {
        if !trust::path_is_trusted(path) {
            return Err(format!(
                "{} does not pass the check the DLL makes before it reads or writes (owner SYSTEM or Administrators, \
                 nobody else may change it); refusing",
                path.display()
            ));
        }
    }
    println!(
        "data folder: {} (SYSTEM and Administrators full control, Users read only)",
        dir.display()
    );
    println!(
        "{}",
        run_tool("icacls.exe", &[dir.display().to_string()])
            .unwrap_or_default()
            .trim()
    );
    Ok(dir)
}

/// Makes Administrators the owner of `path` (and with `tree` of everything inside it), whatever the default owner of an
/// elevated administrator is on this machine: the DLL accepts only SYSTEM or Administrators as the owner.
fn own_by_administrators(path: &Path, tree: bool) -> Result<(), String> {
    let mut args = vec![
        path.display().to_string(),
        "/setowner".to_owned(),
        SID_ADMINISTRATORS.to_owned(),
    ];
    if tree {
        args.push("/T".to_owned());
    }
    run_tool("icacls.exe", &args).map(|_| ())
}

fn write_config(enabled: bool) -> Result<SpikeConfig, String> {
    let path = paths::config_file().ok_or("%ProgramData% does not resolve")?;
    if is_reparse_point(&path) {
        return Err(format!(
            "{} is a junction or symbolic link; refusing to use it",
            path.display()
        ));
    }
    let config = SpikeConfig {
        enabled,
        valid_until: config::now() + DEAD_MAN_SECS,
    };
    std::fs::write(&path, config.to_json()).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    own_by_administrators(&path, false)?;
    Ok(config)
}

/// The config as the DLL reads it (through its own folder check); an error when the DLL would stay disarmed.
fn check_armed_for_the_dll() -> Result<(), String> {
    if trust::load_config().is_some_and(|config| config.is_armed(config::now())) {
        println!("the DLL's folder check accepts the config: armed");
        Ok(())
    } else {
        Err(
            "the DLL would not read this config (its folder check refuses the data folder or config.json); \
             run 'spike.exe status' to see which"
                .to_owned(),
        )
    }
}

/// The legacy registration is stale when a key is present, its InprocServer32 names a file, and that file does not exist.
fn is_stale_legacy(registration: &Registration, file_exists: bool) -> bool {
    (registration.class_key || registration.provider_key) && registration.inproc.is_some() && !file_exists
}

/// Backs up (with `reg.exe export`) and removes the stale legacy provider registration; does nothing when there is none
/// or when its DLL still exists.
fn remove_stale_legacy(data_dir: &Path) -> Result<(), String> {
    let registration = read_registration(LEGACY_CLSID);
    if !registration.class_key && !registration.provider_key {
        println!("legacy provider: not registered, nothing to remove");
        return Ok(());
    }
    let file_exists = registration
        .inproc
        .as_deref()
        .is_some_and(|path| Path::new(path).exists());
    if !is_stale_legacy(&registration, file_exists) {
        println!("legacy provider: registered and its DLL is present (or unknown): left untouched");
        return Ok(());
    }
    let stamp = config::now();
    for (key, label) in [
        (registry::class_key(LEGACY_CLSID), "clsid"),
        (registry::provider_key(LEGACY_CLSID), "provider"),
    ] {
        if !registry::key_exists(&key) {
            continue;
        }
        let backup = data_dir.join(format!("legacy-{label}-{stamp}.reg"));
        run_tool(
            "reg.exe",
            &[
                "export".to_owned(),
                format!("HKLM\\{key}"),
                backup.display().to_string(),
                "/y".to_owned(),
            ],
        )?;
        if !backup.is_file() {
            return Err(format!(
                "the backup {} was not written; the legacy key stays",
                backup.display()
            ));
        }
        registry::delete_tree(&key).map_err(|error| format!("cannot delete {key}: {error}"))?;
        println!(
            "legacy provider: backed up to {} and removed HKLM\\{key}",
            backup.display()
        );
    }
    Ok(())
}

fn clean_legacy() -> Result<(), String> {
    let data_dir = prepare_data_dir()?;
    remove_stale_legacy(&data_dir)?;
    println!("runbook: {}", runbook_hint());
    Ok(())
}

/// Loads the DLL at `path` and calls one of its COM entries (`DllRegisterServer` or `DllUnregisterServer`).
fn call_dll_entry(path: &Path, entry: &str) -> Result<(), String> {
    let wide = HSTRING::from(path.to_string_lossy().as_ref());
    // SAFETY: loads a DLL by full path; the exported entry has the signature `extern "system" fn() -> HRESULT` (the COM
    // contract of DllRegisterServer and DllUnregisterServer), and the module is freed after the call.
    unsafe {
        let module: HMODULE = LoadLibraryExW(&wide, None, LOAD_WITH_ALTERED_SEARCH_PATH)
            .map_err(|error| format!("cannot load {}: {error}", path.display()))?;
        let name = std::ffi::CString::new(entry).map_err(|error| error.to_string())?;
        let result = match GetProcAddress(module, windows::core::PCSTR(name.as_ptr().cast())) {
            Some(address) => {
                let function: extern "system" fn() -> HRESULT = std::mem::transmute(address);
                let code = function();
                if code.is_ok() {
                    Ok(())
                } else {
                    Err(format!("{entry} returned {code:?}"))
                }
            }
            None => Err(format!("{} does not export {entry}", path.display())),
        };
        let _ = FreeLibrary(module);
        result
    }
}

fn install() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let source = exe.parent().ok_or("no folder for spike.exe")?.join(DLL_FILE_NAME);
    if !source.is_file() {
        return Err(format!("{} not found next to spike.exe", DLL_FILE_NAME));
    }
    let install_dir = paths::install_dir().ok_or("%ProgramFiles% does not resolve")?;
    let target = install_dir.join(DLL_FILE_NAME);
    let data_dir = prepare_data_dir()?;
    remove_stale_legacy(&data_dir)?;
    std::fs::create_dir_all(&install_dir)
        .map_err(|error| format!("cannot create {}: {error}", install_dir.display()))?;
    std::fs::copy(&source, &target).map_err(|error| format!("cannot copy the DLL to {}: {error}", target.display()))?;
    println!("DLL copied to {}", target.display());
    let armed = write_config(true)?;
    println!(
        "dead-man timer armed: the DLL is inert after unix time {} (30 minutes from now)",
        armed.valid_until
    );
    check_armed_for_the_dll()?;
    call_dll_entry(&target, "DllRegisterServer")?;
    println!("registered the spike provider {SPIKE_CLSID_TEXT}");
    println!(
        "next: lock with Win+L, watch 10 s, unlock; renew the timer with 'spike.exe arm'; undo with 'spike.exe uninstall --purge'"
    );
    println!("runbook: {}", runbook_hint());
    Ok(())
}

fn arm() -> Result<(), String> {
    let data_dir = paths::data_dir().ok_or("%ProgramData% does not resolve")?;
    if !data_dir.is_dir() {
        return Err("the data folder does not exist: run install first".to_owned());
    }
    let armed = write_config(true)?;
    println!(
        "dead-man timer renewed: the DLL is inert after unix time {}",
        armed.valid_until
    );
    check_armed_for_the_dll()
}

fn uninstall(purge: bool) -> Result<(), String> {
    let target = paths::install_dir().map(|dir| dir.join(DLL_FILE_NAME));
    let mut unregistered = false;
    if let Some(dll) = target.as_deref().filter(|path| path.is_file()) {
        match call_dll_entry(dll, "DllUnregisterServer") {
            Ok(()) => unregistered = true,
            Err(error) => println!("the DLL's own unregistration failed ({error}); deleting the keys directly"),
        }
    }
    if !unregistered {
        registry::unregister().map_err(|error| format!("cannot delete the spike registry keys: {error}"))?;
    }
    println!("unregistered the spike provider {SPIKE_CLSID_TEXT}");
    if paths::config_file().is_some_and(|path| path.is_file()) {
        write_config(false)?;
        println!("config disabled");
    }
    if let Some(dir) = paths::install_dir().filter(|dir| dir.is_dir()) {
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => println!("deleted {}", dir.display()),
            Err(error) => println!(
                "could not delete {} ({error}); it is inert and can be deleted after a restart",
                dir.display()
            ),
        }
    }
    if purge {
        if let Some(dir) = paths::data_dir().filter(|dir| dir.is_dir() && !is_reparse_point(dir)) {
            purge_data_dir(&dir)?;
        }
    } else {
        println!("kept the data folder and its logs (use --purge to delete them)");
    }
    Ok(())
}

/// True for a backup of the legacy registration (`legacy-<label>-<stamp>.reg`, written by `clean-legacy` and `install`).
fn is_legacy_backup(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("legacy-") && name.ends_with(".reg")
}

/// The entries of the data folder that `uninstall --purge` deletes: everything except the legacy registration backups,
/// the only copy of what `clean-legacy` removed.
fn purge_targets<'a>(names: &[&'a str]) -> Vec<&'a str> {
    names.iter().copied().filter(|name| !is_legacy_backup(name)).collect()
}

/// The legacy registration backups in the data folder, sorted by name.
fn legacy_backups(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| is_legacy_backup(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// How to put a backed-up legacy registration back.
const RESTORE_HINT: &str = "restore one in an elevated terminal with: reg import \"<the file>\"";

/// Lists the legacy registration backups (read-only).
fn report_legacy_backups() {
    let backups = paths::data_dir().map(|dir| legacy_backups(&dir)).unwrap_or_default();
    if backups.is_empty() {
        println!("legacy registration backups: none");
        return;
    }
    println!("legacy registration backups ({RESTORE_HINT}):");
    for path in backups {
        println!("  {}", path.display());
    }
}

/// Deletes the logs, the config and everything else in the data folder except the legacy registration backups; the
/// folder itself goes only when nothing is left.
fn purge_data_dir(dir: &Path) -> Result<(), String> {
    let entries: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .flatten()
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
        .collect();
    let names: Vec<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
    let targets = purge_targets(&names);
    for (name, path) in &entries {
        if !targets.contains(&name.as_str()) {
            continue;
        }
        // A link is removed itself, never followed: remove_dir_all does not follow links inside a folder, and a link
        // entry is no directory to symlink_metadata.
        let removed = if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()) {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path))
        };
        removed.map_err(|error| format!("cannot delete {}: {error}", path.display()))?;
    }
    let kept = legacy_backups(dir);
    if kept.is_empty() {
        std::fs::remove_dir(dir).map_err(|error| format!("cannot delete {}: {error}", dir.display()))?;
        println!("deleted {} (copy the logs out first next time)", dir.display());
    } else {
        println!(
            "deleted the logs and the config in {} and kept the legacy registration backups ({RESTORE_HINT}):",
            dir.display()
        );
        for path in kept {
            println!("  {}", path.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_gate_refuses_without_elevation() {
        let refused = format!("{:?}", ExitCode::from(EXIT_NEEDS_ELEVATION));
        for command in [
            Command_::Install,
            Command_::Arm,
            Command_::Uninstall,
            Command_::CleanLegacy,
        ] {
            let result = require_elevation(false, command);
            assert!(result.is_err(), "{command} must refuse without elevation");
            assert_eq!(format!("{:?}", result.unwrap_err()), refused, "{command} exits with 5");
            assert!(
                require_elevation(true, command).is_ok(),
                "{command} passes when elevated"
            );
        }
        for command in [Command_::Status, Command_::S0] {
            assert!(
                require_elevation(false, command).is_ok(),
                "{command} needs no elevation"
            );
        }
    }

    #[test]
    fn the_commands_parse_by_name() {
        for name in ["status", "s0", "install", "arm", "uninstall", "clean-legacy"] {
            assert_eq!(Command_::parse(name).expect("known").to_string(), name);
        }
        assert!(Command_::parse("register").is_none());
    }

    #[test]
    fn the_acl_gives_users_read_only_and_the_admins_and_system_full_control() {
        let args = acl_args(Path::new("C:\\data"));
        assert!(args.contains(&"/inheritance:r".to_owned()));
        assert!(args.iter().any(|arg| arg == "*S-1-5-18:(OI)(CI)F"));
        assert!(args.iter().any(|arg| arg == "*S-1-5-32-544:(OI)(CI)F"));
        assert!(args.iter().any(|arg| arg == "*S-1-5-32-545:(OI)(CI)RX"));
        assert_eq!(args.iter().filter(|arg| arg.contains("S-1-5-32-545")).count(), 1);
    }

    #[test]
    fn purge_keeps_the_legacy_backups_and_deletes_the_rest() {
        let names = [
            "legacy-clsid-1.reg",
            "legacy-provider-1.reg",
            "LEGACY-clsid-2.REG",
            "config.json",
            "Logs",
            "legacy-notes.txt",
            "my-legacy-1.reg",
        ];
        assert_eq!(
            purge_targets(&names),
            vec!["config.json", "Logs", "legacy-notes.txt", "my-legacy-1.reg"]
        );
    }

    #[test]
    fn a_legacy_registration_is_stale_only_when_its_file_is_missing() {
        let with = |class_key, provider_key, inproc: Option<&str>| Registration {
            class_key,
            provider_key,
            inproc: inproc.map(str::to_owned),
        };
        assert!(is_stale_legacy(&with(true, true, Some("C:\\gone.dll")), false));
        assert!(
            !is_stale_legacy(&with(true, true, Some("C:\\here.dll")), true),
            "the DLL exists"
        );
        assert!(!is_stale_legacy(&with(false, false, None), false), "nothing registered");
        assert!(
            !is_stale_legacy(&with(true, true, None), false),
            "no file named: unknown, left alone"
        );
    }
}
