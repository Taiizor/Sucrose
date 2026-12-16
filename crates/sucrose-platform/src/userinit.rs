//! The pure side of Priority startup (TRAY-04, D-36): Sucrose's path in the Winlogon `Userinit` value.
//!
//! `Userinit` is a machine-wide, comma-separated list of programs Windows starts at every sign-in, and the first one
//! must be `userinit.exe`: a wrong value can keep every user from signing in. So every change goes through the
//! transforms and the sequence here, which run (and are tested) on every OS, and the registry code behind
//! `os_windows/userinit.rs` only implements [`UserinitStore`]:
//!
//! - the value is read and changed as text token by token, every token and its order kept, the trailing comma kept;
//! - nothing is written when no token is `userinit.exe`, when the value is not a plain string (or its data is not
//!   well-formed text, [`decode_reg_sz`]), or when the change would leave the value as it is;
//! - the previous value is saved before it is replaced, read back after, and written again when the read-back differs;
//! - the work of the elevated process ([`ElevatedVerb`]) takes no path and no text from its command line: Sucrose's
//!   own path (`sucrose.exe` beside the helper) is the one it writes.

use std::path::Path;

/// The elevated process finished the verb (or had nothing to change).
pub const EXIT_DONE: u8 = 0;
/// The elevated process refused to write: no `userinit.exe` token, a value that is not a plain string, or a path that
/// cannot go into the value.
pub const EXIT_REFUSED: u8 = 2;
/// The value read back after the write was not the one written; the original was written again.
pub const EXIT_NOT_KEPT: u8 = 3;
/// A registry call failed, or the original could not be written again.
pub const EXIT_REGISTRY: u8 = 4;
/// The process is not elevated, so it wrote nothing.
pub const EXIT_NOT_ELEVATED: u8 = 5;

/// What the elevated process of Sucrose can be asked to do. The set is closed: the elevated command line is
/// `--elevated <verb>` and nothing else, so no path or free text ever reaches the process that holds the rights (T-05-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElevatedVerb {
    /// Appends Sucrose's own path to the Userinit value.
    UserinitAdd,
    /// Removes Sucrose's own path from the Userinit value.
    UserinitRemove,
    /// Writes and records the power override of the web engines' processes (Stay Awake off, [`crate::power_override`]).
    PowerOverrideAdd,
    /// Removes the power overrides Sucrose recorded (Stay Awake on, [`crate::power_override`]).
    PowerOverrideRemove,
    /// Replaces the C# Launcher's token by Sucrose's own in one write (the setup's conversion of a C# Priority startup, 05-87).
    UserinitReplaceLegacy,
    /// Removes every machine-wide entry of Sucrose in one prompt: its Userinit token, the recorded power overrides and the
    /// `HKLM\Software\Sucrose` keys (the uninstaller's one elevated step, 05-90, [`uninstall_machine_with`]).
    UninstallMachine,
    /// Installs the lock screen: the checked DLL, the medium received over a one-shot pipe, the protected config, and the
    /// provider registration last (D-17, D-18, [`crate::lock_screen::apply_with`]).
    LockApply,
    /// Removes the lock screen: the two provider keys, then every file of it ([`crate::lock_screen::remove_with`]).
    LockRemove,
    /// Replaces only the installed lock screen DLL while the provider is registered (the updater's step,
    /// [`crate::lock_screen::refresh_with`]).
    LockRefresh,
}

impl ElevatedVerb {
    /// The argument that names the verb on the elevated command line.
    #[must_use]
    pub const fn as_arg(self) -> &'static str {
        match self {
            Self::UserinitAdd => "userinit-add",
            Self::UserinitRemove => "userinit-remove",
            Self::PowerOverrideAdd => "power-override-add",
            Self::PowerOverrideRemove => "power-override-remove",
            Self::UserinitReplaceLegacy => "userinit-replace-legacy",
            Self::UninstallMachine => "uninstall-machine",
            Self::LockApply => "lock-apply",
            Self::LockRemove => "lock-remove",
            Self::LockRefresh => "lock-refresh",
        }
    }

    /// How long the caller waits for the elevated process once it started: 10 minutes for `lock-apply` (it receives a medium of up
    /// to 2 GiB), 60 s for every other verb.
    #[must_use]
    pub const fn wait_limit_ms(self) -> u32 {
        match self {
            Self::LockApply => 10 * 60 * 1000,
            _ => 60 * 1000,
        }
    }

    /// The verb an argument names; nothing else is a verb, so a path or any other text is refused.
    #[must_use]
    pub fn parse(arg: &str) -> Option<Self> {
        [
            Self::UserinitAdd,
            Self::UserinitRemove,
            Self::PowerOverrideAdd,
            Self::PowerOverrideRemove,
            Self::UserinitReplaceLegacy,
            Self::UninstallMachine,
            Self::LockApply,
            Self::LockRemove,
            Self::LockRefresh,
        ]
        .into_iter()
        .find(|verb| verb.as_arg() == arg)
    }
}

/// Why the Userinit value was not read, changed or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UserinitError {
    /// No token of the value is `userinit.exe`: the value is not the one Windows ships, so nothing is written.
    #[error("the Userinit value has no userinit.exe token")]
    NoUserinit,
    /// The value is missing, is not a plain string (REG_SZ), or its data is not well-formed text ([`decode_reg_sz`]).
    #[error("the Userinit value is missing or is not a plain string")]
    NotPlainString,
    /// The path cannot be a token: it is empty, names no folder, or holds a comma, a double quote or a control character.
    #[error("the path cannot go into the Userinit value")]
    BadPath,
    /// A registry call failed.
    #[error("{context} failed with OS error {code}")]
    Registry {
        /// What was being done.
        context: &'static str,
        /// The OS error code.
        code: i32,
    },
    /// The value read back after the write was not the one written.
    #[error("the Userinit value read back differs from the one written")]
    NotKept {
        /// Whether the original value was written again.
        restored: bool,
    },
}

/// What [`apply_with`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// The value already was as wanted: nothing, not even the backup, was written.
    Unchanged,
    /// The value was changed and reads back as wanted.
    Written,
}

/// The Userinit value and the backup key, as [`apply_with`] uses them. The registry implements it on Windows; the tests
/// use an in-memory store.
pub trait UserinitStore {
    /// The current value.
    ///
    /// # Errors
    /// [`UserinitError::NotPlainString`] when it is missing, not a string or not well-formed text
    /// ([`decode_reg_sz`]), [`UserinitError::Registry`] otherwise.
    fn read(&mut self) -> Result<String, UserinitError>;
    /// Saves `original` (and when) before the value is replaced.
    ///
    /// # Errors
    /// [`UserinitError::Registry`] when the backup cannot be written; the value is then left alone.
    fn write_backup(&mut self, original: &str) -> Result<(), UserinitError>;
    /// Replaces the value.
    ///
    /// # Errors
    /// [`UserinitError::Registry`] when the value cannot be written.
    fn write(&mut self, value: &str) -> Result<(), UserinitError>;
}

/// The text of a plain string value (REG_SZ) from its bytes, UTF-16 in little-endian order, read strictly: the value is
/// rewritten from this text and saved from it as the backup, so data that would not come back as it is stored is not
/// text to work on. The text ends at the first NUL, or at the end of the data when there is none (the registry stores
/// a string with or without its terminator); more NULs after it are accepted.
///
/// # Errors
/// [`UserinitError::NotPlainString`] for an odd number of bytes, for anything but NULs after the first NUL, and for
/// units that are not UTF-16 text (an unpaired surrogate). Nothing is replaced or dropped to make the data fit.
pub fn decode_reg_sz(bytes: &[u8]) -> Result<String, UserinitError> {
    let (pairs, odd) = bytes.as_chunks::<2>();
    if !odd.is_empty() {
        return Err(UserinitError::NotPlainString);
    }
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    let (text, after) = units.split_at(end);
    if after.iter().any(|unit| *unit != 0) {
        return Err(UserinitError::NotPlainString);
    }
    String::from_utf16(text).map_err(|_| UserinitError::NotPlainString)
}

/// `text` without surrounding blanks and one pair of double quotes, and without the verbatim prefix Windows puts before
/// a drive path.
fn bare(text: &str) -> &str {
    let text = text.trim();
    let text = text
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(text)
        .trim();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest,
        _ => text,
    }
}

/// The tokens of a Userinit value: split on commas, blanks around a token dropped, empty tokens dropped.
fn tokens(value: &str) -> Vec<&str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect()
}

/// The value made of `tokens`: comma separated, with the trailing comma Windows' own value has.
fn join(tokens: &[&str]) -> String {
    let mut value = tokens.join(",");
    value.push(',');
    value
}

/// Whether a token is `userinit.exe`: its file name, quotes ignored, ASCII case ignored.
fn is_userinit(token: &str) -> bool {
    bare(token)
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("userinit.exe"))
}

/// Whether some token of `value` is `userinit.exe`.
#[must_use]
pub fn has_userinit(value: &str) -> bool {
    tokens(value).into_iter().any(is_userinit)
}

/// `path` as a comparison key: quotes and verbatim prefix dropped, ASCII lower case, and a `.dll` ending read as
/// `.exe`. The legacy helper (Skylark `WindowsStartupPriority`) wrote the path with the extension forced to `.exe` but
/// looked for it and removed it as a substring of the path as given: that matched for the C# Launcher, whose path
/// always ends in `.exe`, and for no caller with another ending. Here both spellings are one file.
fn key(path: &str) -> String {
    let mut key = bare(path).to_ascii_lowercase();
    if let Some(stem) = key.strip_suffix(".dll") {
        key = format!("{stem}.exe");
    }
    key
}

/// Whether two paths name the same file as far as the Userinit value is concerned: quotes, ASCII case and the legacy
/// `.dll`/`.exe` spelling are ignored.
#[must_use]
pub fn same_path(a: &str, b: &str) -> bool {
    key(a) == key(b)
}

/// `path` as a token: in double quotes when it holds a blank (and is not quoted yet), as it is otherwise.
#[must_use]
pub fn quote_if_needed(path: &str) -> String {
    let path = path.trim();
    let quoted = path.len() > 1 && path.starts_with('"') && path.ends_with('"');
    if !quoted && path.chars().any(char::is_whitespace) {
        format!("\"{path}\"")
    } else {
        path.to_owned()
    }
}

/// Checks `ours` can be a token: not empty, a path with a folder, and none of the characters that would split or
/// break the value.
fn checked(ours: &str) -> Result<&str, UserinitError> {
    let path = bare(ours);
    let usable =
        !path.is_empty() && path.contains(['\\', '/']) && !path.chars().any(|c| c == ',' || c == '"' || c.is_control());
    if usable { Ok(path) } else { Err(UserinitError::BadPath) }
}

/// Whether some token of `current` is `ours` (see [`same_path`]).
#[must_use]
pub fn has_token(current: &str, ours: &str) -> bool {
    tokens(current).into_iter().any(|token| same_path(token, ours))
}

/// Whether a read of the Userinit value shows a token that is `ours`, for a caller that has to tell "not there" from
/// "cannot say" ([`crate::Platform::userinit_exists`]); `read` is what the read gave.
///
/// A value that is missing or is not a plain string ([`UserinitError::NotPlainString`]) is `Ok(false)`, not an error:
/// the elevated verb never writes a token into such a value and refuses to change one, so there is no token of
/// Sucrose's own that a removal could take out, and an error here would keep a stored Priority from ever being left
/// (every try would ask the user and end in that refusal).
///
/// # Errors
/// The error of a read that failed (access denied or another registry error): whether the token is there is not known.
pub fn token_exists(read: Result<String, UserinitError>, ours: &str) -> Result<bool, UserinitError> {
    match read {
        Ok(value) => Ok(has_token(&value, ours)),
        Err(UserinitError::NotPlainString) => Ok(false),
        Err(error) => Err(error),
    }
}

/// `current` with `ours` added: every token kept in order, `ours` last, the value ending with a comma. When a
/// token already is `ours` the value is returned as it is, so nothing is written for it.
///
/// # Errors
/// [`UserinitError::NoUserinit`] when no token is `userinit.exe`; [`UserinitError::BadPath`] when `ours` cannot be a token.
pub fn add_token(current: &str, ours: &str) -> Result<String, UserinitError> {
    let path = checked(ours)?;
    let kept = tokens(current);
    if !kept.iter().copied().any(is_userinit) {
        return Err(UserinitError::NoUserinit);
    }
    if has_token(current, path) {
        return Ok(current.to_owned());
    }
    let ours = quote_if_needed(path);
    let mut all = kept;
    all.push(&ours);
    Ok(join(&all))
}

/// `current` without the tokens that are `ours` (see [`same_path`]); every other token, the C# Launcher's included,
/// stays in order and the value ends with a comma. When no token is `ours` the value is returned as it is.
#[must_use]
pub fn remove_tokens(current: &str, ours: &str) -> String {
    let all = tokens(current);
    let kept: Vec<&str> = all.iter().copied().filter(|token| !same_path(token, ours)).collect();
    if kept.len() == all.len() {
        current.to_owned()
    } else {
        join(&kept)
    }
}

/// The change of one value, written once for the registry and the tests: read, compute, return when nothing changes,
/// save the original, write, read back, and write the original again when the read-back differs. The value written
/// always has a `userinit.exe` token, whatever `transform` returns.
///
/// # Errors
/// What the store or the transform report; [`UserinitError::NotKept`] when the read-back differs.
pub fn apply_with(
    store: &mut impl UserinitStore,
    transform: impl FnOnce(&str) -> Result<String, UserinitError>,
) -> Result<Applied, UserinitError> {
    let original = store.read()?;
    let wanted = transform(&original)?;
    if wanted == original {
        return Ok(Applied::Unchanged);
    }
    if !has_userinit(&wanted) {
        return Err(UserinitError::NoUserinit);
    }
    store.write_backup(&original)?;
    store.write(&wanted)?;
    if store.read().is_ok_and(|kept| kept == wanted) {
        return Ok(Applied::Written);
    }
    let restored = store.write(&original).is_ok();
    Err(UserinitError::NotKept { restored })
}

/// The path of the C# Launcher for the service `exe` (`<root>\App\sucrose.exe`): `<root>\Sucrose.Launcher\Sucrose.Launcher.exe`,
/// the program whose path the C# Priority startup wrote into the Userinit value. `None` when `exe` has no two folders above it.
#[must_use]
pub fn legacy_launcher_of(exe: &Path) -> Option<String> {
    let text = exe.to_str()?;
    let app = text.rsplit_once(['\\', '/'])?.0;
    let root = app.rsplit_once(['\\', '/'])?.0;
    if root.is_empty() {
        return None;
    }
    Some(format!(r"{root}\Sucrose.Launcher\Sucrose.Launcher.exe"))
}

/// `current` with the tokens that are the C# Launcher `legacy` (see [`same_path`]: quotes, ASCII case and the `.dll`/`.exe`
/// spelling ignored) removed and `ours` added last, in one value, so the conversion of a C# Priority startup is one write. Every
/// other token keeps its place and the value ends with a comma. When the result would be `current` it is returned as it is, so
/// nothing is written for it.
///
/// # Errors
/// [`UserinitError::NoUserinit`] when no token is `userinit.exe`; [`UserinitError::BadPath`] when `ours` cannot be a token.
pub fn replace_legacy_token(current: &str, legacy: &str, ours: &str) -> Result<String, UserinitError> {
    let path = checked(ours)?;
    let all = tokens(current);
    if !all.iter().copied().any(is_userinit) {
        return Err(UserinitError::NoUserinit);
    }
    let own = quote_if_needed(path);
    let mut kept: Vec<&str> = all.iter().copied().filter(|token| !same_path(token, legacy)).collect();
    let removed = kept.len() != all.len();
    let has_own = kept.iter().any(|token| same_path(token, path));
    if !removed && has_own {
        return Ok(current.to_owned());
    }
    if !has_own {
        kept.push(&own);
    }
    Ok(join(&kept))
}

/// The work of the elevated process: `verb` for `exe` (Sucrose's own path, the token) on `store`, and the exit code that tells
/// the caller what came of it ([`EXIT_DONE`] and the others). A process that is not elevated touches nothing.
pub fn run_verb_with(verb: ElevatedVerb, elevated: bool, exe: &Path, store: &mut impl UserinitStore) -> u8 {
    if !elevated {
        return EXIT_NOT_ELEVATED;
    }
    let Some(ours) = exe.to_str() else {
        return EXIT_REFUSED;
    };
    // The power overrides are not the Userinit value's work ([`crate::power_override`]): such a verb never reaches the store.
    let outcome = match verb {
        ElevatedVerb::UserinitAdd => apply_with(store, |current| add_token(current, ours)),
        ElevatedVerb::UserinitRemove => apply_with(store, |current| Ok(remove_tokens(current, ours))),
        ElevatedVerb::UserinitReplaceLegacy => {
            // The C# token is derived from the service path, never taken from the command line.
            let Some(legacy) = legacy_launcher_of(exe) else {
                return EXIT_REFUSED;
            };
            apply_with(store, |current| replace_legacy_token(current, &legacy, ours))
        }
        // The uninstaller's step has its own stores and entry point ([`uninstall_machine_with`]): it never reaches this one.
        // The lock screen verbs have their own machine ([`crate::lock_screen`]): they never reach the Userinit store.
        ElevatedVerb::PowerOverrideAdd
        | ElevatedVerb::PowerOverrideRemove
        | ElevatedVerb::UninstallMachine
        | ElevatedVerb::LockApply
        | ElevatedVerb::LockRemove
        | ElevatedVerb::LockRefresh => {
            return EXIT_REFUSED;
        }
    };
    match outcome {
        Ok(_) => EXIT_DONE,
        Err(error) => exit_code(&error),
    }
}

/// The exit code that tells the caller why a change of the Userinit value or of a machine key did not happen.
fn exit_code(error: &UserinitError) -> u8 {
    match error {
        UserinitError::NoUserinit | UserinitError::NotPlainString | UserinitError::BadPath => EXIT_REFUSED,
        UserinitError::NotKept { restored: true } => EXIT_NOT_KEPT,
        UserinitError::NotKept { restored: false } | UserinitError::Registry { .. } => EXIT_REGISTRY,
    }
}

/// The machine-wide registry keys of Sucrose that are not the Userinit value or the power overrides, as
/// [`uninstall_machine_with`] removes them; the registry implements it on Windows and the tests use memory.
pub trait MachineKeyStore {
    /// Deletes the backup key `HKLM\Software\Sucrose\UserinitBackup`; a key that is not there is success.
    ///
    /// # Errors
    /// [`UserinitError::Registry`] when the key could not be deleted.
    fn delete_backup(&mut self) -> Result<(), UserinitError>;
    /// Deletes `HKLM\Software\Sucrose` when it holds no value and no subkey; a key that is not there is success.
    ///
    /// # Errors
    /// [`UserinitError::Registry`] when the key could not be read or deleted.
    fn delete_root_if_empty(&mut self) -> Result<(), UserinitError>;
}

/// The work of `uninstall-machine`, the uninstaller's one elevated step (05-90): removes Sucrose's own token `exe` from the Userinit
/// value (every other token stays), then the recorded power overrides ([`crate::power_override::remove_recorded`]), then the
/// `UserinitBackup` key and `HKLM\Software\Sucrose` when nothing else is left in it, and last the lock screen
/// ([`crate::lock_screen::remove_with`]: its two provider keys, then its folder, 05-113). Every step is tried, and the exit code is the
/// first failure's ([`EXIT_DONE`] when none failed). The one exception is the backup key: it holds the value from before Sucrose
/// changed it, which is the way back while the token may still be there, so it stays when the token could not be removed. A value
/// that is missing or not a plain string holds no token of ours, so that is not a failure. A process that is not elevated touches
/// nothing, not even a read.
pub fn uninstall_machine_with(
    elevated: bool,
    exe: &Path,
    userinit: &mut impl UserinitStore,
    overrides: &mut impl crate::power_override::OverrideStore,
    keys: &mut impl MachineKeyStore,
    lock: &mut impl crate::lock_screen::LockMachine,
) -> u8 {
    if !elevated {
        return EXIT_NOT_ELEVATED;
    }
    let Some(ours) = exe.to_str() else {
        return EXIT_REFUSED;
    };
    let mut first = EXIT_DONE;
    let mut note = |code: u8| {
        if first == EXIT_DONE {
            first = code;
        }
    };
    let token = match apply_with(userinit, |current| Ok(remove_tokens(current, ours))) {
        Ok(_) | Err(UserinitError::NotPlainString) => EXIT_DONE,
        Err(error) => exit_code(&error),
    };
    note(token);
    note(crate::power_override::remove_recorded(true, overrides));
    if token == EXIT_DONE {
        note(keys.delete_backup().err().map_or(EXIT_DONE, |error| exit_code(&error)));
    }
    note(
        keys.delete_root_if_empty()
            .err()
            .map_or(EXIT_DONE, |error| exit_code(&error)),
    );
    note(crate::lock_screen::remove_with(true, lock));
    first
}

/// What an exit code of the elevated process means to the caller of [`crate::Platform::run_elevated`].
///
/// # Errors
/// [`crate::ElevateError::Refused`] for 2, [`crate::ElevateError::NotKept`] for 3 and [`crate::ElevateError::Failed`] for
/// every other code that is not [`EXIT_DONE`] (4 a registry error, 5 a process that was not elevated).
pub fn elevate_result(code: u32) -> Result<(), crate::ElevateError> {
    use crate::ElevateError;
    match u8::try_from(code) {
        Ok(EXIT_DONE) => Ok(()),
        Ok(EXIT_REFUSED) => Err(ElevateError::Refused),
        Ok(EXIT_NOT_KEPT) => Err(ElevateError::NotKept),
        Ok(EXIT_REGISTRY) => Err(ElevateError::Failed("a registry call failed".to_owned())),
        Ok(EXIT_NOT_ELEVATED) => Err(ElevateError::Failed("the process was not elevated".to_owned())),
        Ok(crate::lock_screen::EXIT_MEDIUM) => Err(ElevateError::Failed(
            "the medium did not arrive or was refused".to_owned(),
        )),
        Ok(crate::lock_screen::EXIT_FILES) => Err(ElevateError::Failed("a file step failed".to_owned())),
        _ => Err(ElevateError::Failed(format!(
            "the elevated process ended with code {code}"
        ))),
    }
}

/// The Userinit value now, read-only; an error where there is none (every OS but Windows) or it cannot be read.
///
/// # Errors
/// [`UserinitError::NotPlainString`] when the value is missing, not a string or not available on this OS.
pub fn current_value() -> Result<String, UserinitError> {
    crate::imp::userinit_value()
}

/// `secs` seconds after 1970-01-01 as an ISO 8601 UTC time (`2026-12-04T10:20:30Z`), for the time the backup was saved.
#[must_use]
pub fn iso_utc(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    // The civil-from-days algorithm (days since 1970-01-01 to year, month, day).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: &str = r"C:\WINDOWS\system32\userinit.exe,";
    const OURS: &str = r"C:\Users\someone\AppData\Local\Sucrose\sucrose.exe";

    /// A store in memory that records its calls, and can be told to read back something else.
    struct Memory {
        value: String,
        backup: Option<String>,
        calls: Vec<String>,
        /// The value every read after the first write returns instead of the real one.
        read_back: Option<String>,
        wrote: bool,
    }

    impl Memory {
        fn new(value: &str) -> Self {
            Self {
                value: value.to_owned(),
                backup: None,
                calls: Vec::new(),
                read_back: None,
                wrote: false,
            }
        }
    }

    impl UserinitStore for Memory {
        fn read(&mut self) -> Result<String, UserinitError> {
            self.calls.push("read".to_owned());
            match (&self.read_back, self.wrote) {
                (Some(other), true) => Ok(other.clone()),
                _ => Ok(self.value.clone()),
            }
        }

        fn write_backup(&mut self, original: &str) -> Result<(), UserinitError> {
            self.calls.push("backup".to_owned());
            self.backup = Some(original.to_owned());
            Ok(())
        }

        fn write(&mut self, value: &str) -> Result<(), UserinitError> {
            self.calls.push(format!("write {value}"));
            self.value = value.to_owned();
            // The read-back stays the other value only until the original is written again.
            self.wrote = self.read_back.is_none() || value != DEFAULT;
            Ok(())
        }
    }

    #[test]
    fn userinit_apply_backs_up_before_writing() {
        let mut store = Memory::new(DEFAULT);

        let applied = apply_with(&mut store, |current| add_token(current, OURS));

        assert_eq!(applied, Ok(Applied::Written));
        let wanted = format!("{DEFAULT}{OURS},");
        assert_eq!(
            store.calls,
            [
                "read".to_owned(),
                "backup".to_owned(),
                format!("write {wanted}"),
                "read".to_owned()
            ],
            "read, backup, write, read back"
        );
        assert_eq!(
            store.backup.as_deref(),
            Some(DEFAULT),
            "the backup holds the value before the change"
        );
        assert_eq!(store.value, wanted);
    }

    #[test]
    fn userinit_apply_restores_the_original_on_a_read_back_mismatch() {
        let mut store = Memory::new(DEFAULT);
        store.read_back = Some(r"C:\other\userinit.exe,".to_owned());

        let applied = apply_with(&mut store, |current| add_token(current, OURS));

        assert_eq!(applied, Err(UserinitError::NotKept { restored: true }));
        assert_eq!(store.value, DEFAULT, "the original was written again");
        assert_eq!(
            store.calls.last().map(String::as_str),
            Some(format!("write {DEFAULT}").as_str())
        );
    }

    #[test]
    fn userinit_add_when_present_writes_nothing() {
        let present = format!("{DEFAULT}{OURS},");
        let mut store = Memory::new(&present);

        let applied = apply_with(&mut store, |current| add_token(current, OURS));

        assert_eq!(applied, Ok(Applied::Unchanged));
        assert_eq!(store.calls, ["read"], "no backup and no write");
        assert_eq!(store.backup, None);
    }

    #[test]
    fn userinit_remove_when_absent_writes_nothing() {
        let mut store = Memory::new(DEFAULT);

        let applied = apply_with(&mut store, |current| Ok(remove_tokens(current, OURS)));

        assert_eq!(applied, Ok(Applied::Unchanged));
        assert_eq!(store.calls, ["read"], "no backup and no write");
    }

    #[test]
    fn userinit_without_a_userinit_token_is_never_written() {
        let mut store = Memory::new(r"C:\tools\other.exe,");

        let applied = apply_with(&mut store, |current| add_token(current, OURS));

        assert_eq!(applied, Err(UserinitError::NoUserinit));
        assert_eq!(store.calls, ["read"]);
        // A transform that would drop the token is refused before the write as well.
        let mut store = Memory::new(DEFAULT);
        let applied = apply_with(&mut store, |_| Ok("C:\\x\\y.exe,".to_owned()));
        assert_eq!(applied, Err(UserinitError::NoUserinit));
        assert_eq!(store.calls, ["read"], "nothing is written");
    }

    #[test]
    fn userinit_a_failed_backup_leaves_the_value_alone() {
        struct NoBackup(Memory);
        impl UserinitStore for NoBackup {
            fn read(&mut self) -> Result<String, UserinitError> {
                self.0.read()
            }
            fn write_backup(&mut self, _: &str) -> Result<(), UserinitError> {
                self.0.calls.push("backup".to_owned());
                Err(UserinitError::Registry {
                    context: "backup",
                    code: 5,
                })
            }
            fn write(&mut self, value: &str) -> Result<(), UserinitError> {
                self.0.write(value)
            }
        }
        let mut store = NoBackup(Memory::new(DEFAULT));

        let applied = apply_with(&mut store, |current| add_token(current, OURS));

        assert!(matches!(applied, Err(UserinitError::Registry { .. })));
        assert_eq!(store.0.calls, ["read", "backup"], "no write without a backup");
        assert_eq!(store.0.value, DEFAULT);
    }

    #[test]
    fn the_lock_verbs_parse_and_lock_apply_waits_ten_minutes() {
        for (arg, verb) in [
            ("lock-apply", ElevatedVerb::LockApply),
            ("lock-remove", ElevatedVerb::LockRemove),
            ("lock-refresh", ElevatedVerb::LockRefresh),
        ] {
            assert_eq!(ElevatedVerb::parse(arg), Some(verb));
            assert_eq!(verb.as_arg(), arg);
            for other in [
                format!("{arg} "),
                arg.to_uppercase(),
                format!("{arg}=C:\\x"),
                format!("{arg} C:\\x"),
            ] {
                assert_eq!(ElevatedVerb::parse(&other), None, "{other:?}");
            }
        }
        assert_eq!(ElevatedVerb::parse("lock"), None);
        assert_eq!(ElevatedVerb::LockApply.wait_limit_ms(), 600_000);
        for verb in [
            ElevatedVerb::LockRemove,
            ElevatedVerb::LockRefresh,
            ElevatedVerb::UserinitAdd,
            ElevatedVerb::PowerOverrideAdd,
            ElevatedVerb::UninstallMachine,
        ] {
            assert_eq!(verb.wait_limit_ms(), 60_000, "{verb:?}");
        }
        assert!(matches!(
            elevate_result(u32::from(crate::lock_screen::EXIT_MEDIUM)),
            Err(crate::ElevateError::Failed(_))
        ));
    }

    #[test]
    fn userinit_a_process_that_is_not_elevated_touches_nothing() {
        let mut store = Memory::new(DEFAULT);

        for verb in [
            ElevatedVerb::UserinitAdd,
            ElevatedVerb::UserinitRemove,
            ElevatedVerb::PowerOverrideAdd,
            ElevatedVerb::PowerOverrideRemove,
            ElevatedVerb::UserinitReplaceLegacy,
            ElevatedVerb::UninstallMachine,
            ElevatedVerb::LockApply,
            ElevatedVerb::LockRemove,
            ElevatedVerb::LockRefresh,
        ] {
            assert_eq!(
                run_verb_with(verb, false, Path::new(OURS), &mut store),
                EXIT_NOT_ELEVATED
            );
        }

        assert!(store.calls.is_empty(), "not even a read: {:?}", store.calls);
    }

    #[test]
    fn userinit_a_power_verb_never_reaches_the_userinit_value() {
        let mut store = Memory::new(DEFAULT);

        for verb in [
            ElevatedVerb::PowerOverrideAdd,
            ElevatedVerb::PowerOverrideRemove,
            ElevatedVerb::UninstallMachine,
            ElevatedVerb::LockApply,
            ElevatedVerb::LockRemove,
            ElevatedVerb::LockRefresh,
        ] {
            assert_eq!(run_verb_with(verb, true, Path::new(OURS), &mut store), EXIT_REFUSED);
        }

        assert!(store.calls.is_empty(), "not even a read: {:?}", store.calls);
        assert_eq!(store.value, DEFAULT);
    }

    #[test]
    fn userinit_verbs_map_their_outcome_to_the_documented_exit_codes() {
        let exe = Path::new(OURS);
        let mut store = Memory::new(DEFAULT);
        assert_eq!(
            run_verb_with(ElevatedVerb::UserinitAdd, true, exe, &mut store),
            EXIT_DONE
        );
        assert!(has_token(&store.value, OURS));
        assert_eq!(
            run_verb_with(ElevatedVerb::UserinitAdd, true, exe, &mut store),
            EXIT_DONE,
            "twice"
        );
        assert_eq!(
            run_verb_with(ElevatedVerb::UserinitRemove, true, exe, &mut store),
            EXIT_DONE
        );
        assert_eq!(store.value, DEFAULT);

        let mut no_userinit = Memory::new("C:\\a\\b.exe,");
        assert_eq!(
            run_verb_with(ElevatedVerb::UserinitAdd, true, exe, &mut no_userinit),
            EXIT_REFUSED
        );

        let mut mismatch = Memory::new(DEFAULT);
        mismatch.read_back = Some("C:\\a\\userinit.exe,".to_owned());
        assert_eq!(
            run_verb_with(ElevatedVerb::UserinitAdd, true, exe, &mut mismatch),
            EXIT_NOT_KEPT
        );
        assert_eq!(mismatch.value, DEFAULT);
    }

    /// The UTF-16 units of `text`.
    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// The bytes the registry holds for `units` (little endian).
    fn reg_bytes(units: &[u16]) -> Vec<u8> {
        units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
    }

    /// A value with our token whose other program's token holds an unpaired surrogate.
    fn lone_surrogate_value() -> Vec<u8> {
        let mut value = units(&format!(r"{DEFAULT}C:\tools\a"));
        value.push(0xD800);
        value.extend(units(&format!("b.exe,{OURS},")));
        value.push(0);
        reg_bytes(&value)
    }

    /// The default value, terminated, with more text after the terminator.
    fn data_after_the_terminator() -> Vec<u8> {
        let mut value = units(DEFAULT);
        value.push(0);
        value.extend(units(r"C:\tools\hidden.exe,"));
        value.push(0);
        reg_bytes(&value)
    }

    /// The default value, terminated, with one byte too many.
    fn odd_length_value() -> Vec<u8> {
        let mut value = units(DEFAULT);
        value.push(0);
        let mut bytes = reg_bytes(&value);
        bytes.push(0x41);
        bytes
    }

    #[test]
    fn userinit_reg_sz_text_is_read_with_or_without_its_terminator() {
        let text = units(DEFAULT);
        assert_eq!(
            decode_reg_sz(&reg_bytes(&text)).as_deref(),
            Ok(DEFAULT),
            "no terminator"
        );
        let mut terminated = text.clone();
        terminated.push(0);
        assert_eq!(
            decode_reg_sz(&reg_bytes(&terminated)).as_deref(),
            Ok(DEFAULT),
            "terminated"
        );
        terminated.push(0);
        assert_eq!(
            decode_reg_sz(&reg_bytes(&terminated)).as_deref(),
            Ok(DEFAULT),
            "a second NUL"
        );
        assert_eq!(decode_reg_sz(&[]).as_deref(), Ok(""));
        assert_eq!(decode_reg_sz(&[0, 0]).as_deref(), Ok(""));
        // A character outside the basic plane is a surrogate pair, which is text.
        let paired = format!(r"{DEFAULT}C:\tools\{}.exe,", '\u{1F600}');
        assert_eq!(
            decode_reg_sz(&reg_bytes(&units(&paired))).as_deref(),
            Ok(paired.as_str())
        );
    }

    #[test]
    fn userinit_reg_sz_data_that_is_not_well_formed_is_not_a_plain_string() {
        let refused = Err(UserinitError::NotPlainString);
        assert_eq!(
            decode_reg_sz(&lone_surrogate_value()),
            refused,
            "an unpaired high surrogate"
        );
        let mut low = units(DEFAULT);
        low.push(0xDC00);
        assert_eq!(decode_reg_sz(&reg_bytes(&low)), refused, "an unpaired low surrogate");
        assert_eq!(
            decode_reg_sz(&data_after_the_terminator()),
            refused,
            "text after the first NUL"
        );
        assert_eq!(decode_reg_sz(&odd_length_value()), refused, "an odd number of bytes");
        assert_eq!(decode_reg_sz(&[0x41]), refused, "one byte");
    }

    /// A store over the raw bytes of the value, read the way the registry store reads them.
    struct Raw {
        bytes: Vec<u8>,
        backup: Option<String>,
        calls: Vec<String>,
    }

    impl Raw {
        fn new(bytes: Vec<u8>) -> Self {
            Self {
                bytes,
                backup: None,
                calls: Vec::new(),
            }
        }
    }

    impl UserinitStore for Raw {
        fn read(&mut self) -> Result<String, UserinitError> {
            self.calls.push("read".to_owned());
            decode_reg_sz(&self.bytes)
        }

        fn write_backup(&mut self, original: &str) -> Result<(), UserinitError> {
            self.calls.push("backup".to_owned());
            self.backup = Some(original.to_owned());
            Ok(())
        }

        fn write(&mut self, value: &str) -> Result<(), UserinitError> {
            self.calls.push(format!("write {value}"));
            let mut stored = units(value);
            stored.push(0);
            self.bytes = reg_bytes(&stored);
            Ok(())
        }
    }

    #[test]
    fn userinit_a_value_that_is_not_well_formed_is_refused_untouched_and_never_backed_up() {
        for (name, bytes) in [
            ("an unpaired surrogate", lone_surrogate_value()),
            ("text after the first NUL", data_after_the_terminator()),
            ("an odd number of bytes", odd_length_value()),
        ] {
            for verb in [ElevatedVerb::UserinitAdd, ElevatedVerb::UserinitRemove] {
                let mut store = Raw::new(bytes.clone());

                assert_eq!(
                    run_verb_with(verb, true, Path::new(OURS), &mut store),
                    EXIT_REFUSED,
                    "{name}, {verb:?}"
                );

                assert_eq!(store.calls, ["read"], "{name}, {verb:?}: no backup and no write");
                assert_eq!(store.backup, None, "{name}, {verb:?}");
                assert_eq!(store.bytes, bytes, "{name}, {verb:?}: the value is as it was");
            }
            // The read of the service says there is no token it could remove, not that the read failed.
            assert_eq!(token_exists(decode_reg_sz(&bytes), OURS), Ok(false), "{name}");
        }
    }

    #[test]
    fn userinit_a_well_formed_value_is_backed_up_as_it_was_stored() {
        let mut original = units(DEFAULT);
        original.push(0);
        let mut store = Raw::new(reg_bytes(&original));

        assert_eq!(
            run_verb_with(ElevatedVerb::UserinitAdd, true, Path::new(OURS), &mut store),
            EXIT_DONE
        );

        assert_eq!(store.backup.as_deref(), Some(DEFAULT));
        let wanted = format!("{DEFAULT}{OURS},");
        assert_eq!(
            store.calls,
            [
                "read".to_owned(),
                "backup".to_owned(),
                format!("write {wanted}"),
                "read".to_owned()
            ]
        );
        assert_eq!(decode_reg_sz(&store.bytes).as_deref(), Ok(wanted.as_str()));
    }

    #[test]
    fn userinit_a_read_that_failed_is_not_an_absent_token() {
        let present = format!("{DEFAULT}{OURS},");
        assert_eq!(token_exists(Ok(present), OURS), Ok(true));
        assert_eq!(token_exists(Ok(DEFAULT.to_owned()), OURS), Ok(false));
        // No such value, or one the elevated verb refuses to change: nothing of Sucrose's own can be removed there.
        assert_eq!(token_exists(Err(UserinitError::NotPlainString), OURS), Ok(false));
        // The read itself failed (access denied here): "cannot say" must not be read as "not there".
        let denied = UserinitError::Registry {
            context: "RegOpenKeyExW",
            code: -2_147_024_891,
        };
        assert_eq!(token_exists(Err(denied.clone()), OURS), Err(denied));
    }

    #[test]
    fn userinit_exit_codes_map_to_elevate_errors() {
        use crate::ElevateError;
        assert_eq!(elevate_result(0), Ok(()));
        assert_eq!(elevate_result(2), Err(ElevateError::Refused));
        assert_eq!(elevate_result(3), Err(ElevateError::NotKept));
        for code in [1, 4, 5, 64, 255, 256, 0x8000_0000] {
            assert!(matches!(elevate_result(code), Err(ElevateError::Failed(_))), "{code}");
        }
    }

    #[test]
    fn userinit_the_closed_verb_set_takes_no_path() {
        assert_eq!(ElevatedVerb::parse("userinit-add"), Some(ElevatedVerb::UserinitAdd));
        assert_eq!(
            ElevatedVerb::parse("userinit-remove"),
            Some(ElevatedVerb::UserinitRemove)
        );
        for other in [
            "",
            "userinit-add ",
            "USERINIT-ADD",
            r"C:\x",
            "userinit-add=C:\\x",
            "--elevated",
        ] {
            assert_eq!(ElevatedVerb::parse(other), None, "{other:?}");
        }
        assert_eq!(
            ElevatedVerb::parse("power-override-add"),
            Some(ElevatedVerb::PowerOverrideAdd)
        );
        assert_eq!(
            ElevatedVerb::parse("power-override-remove"),
            Some(ElevatedVerb::PowerOverrideRemove)
        );
        for other in [
            "power-override-add ",
            "POWER-OVERRIDE-ADD",
            "power-override-add=sucrose.exe",
            "power-override",
        ] {
            assert_eq!(ElevatedVerb::parse(other), None, "{other:?}");
        }
        assert_eq!(
            ElevatedVerb::parse("userinit-replace-legacy"),
            Some(ElevatedVerb::UserinitReplaceLegacy)
        );
        for other in [
            "userinit-replace-legacy ",
            "USERINIT-REPLACE-LEGACY",
            "userinit-replace-legacy=C:\\x",
            "userinit-replace",
        ] {
            assert_eq!(ElevatedVerb::parse(other), None, "{other:?}");
        }
        assert_eq!(
            ElevatedVerb::parse("uninstall-machine"),
            Some(ElevatedVerb::UninstallMachine)
        );
        for other in [
            "uninstall-machine ",
            "UNINSTALL-MACHINE",
            "uninstall-machine=C:\\x",
            "uninstall",
        ] {
            assert_eq!(ElevatedVerb::parse(other), None, "{other:?}");
        }
        for verb in [
            ElevatedVerb::UserinitAdd,
            ElevatedVerb::UserinitRemove,
            ElevatedVerb::PowerOverrideAdd,
            ElevatedVerb::PowerOverrideRemove,
            ElevatedVerb::UserinitReplaceLegacy,
            ElevatedVerb::UninstallMachine,
            ElevatedVerb::LockApply,
            ElevatedVerb::LockRemove,
            ElevatedVerb::LockRefresh,
        ] {
            assert_eq!(ElevatedVerb::parse(verb.as_arg()), Some(verb));
        }
    }

    #[test]
    fn userinit_iso_time_is_utc_with_a_calendar() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400 + 86_399), "2000-02-29T23:59:59Z");
        assert_eq!(iso_utc(1_796_378_430), "2026-12-04T10:00:30Z");
    }

    const LEGACY: &str = r"C:\Users\someone\AppData\Local\Sucrose\Sucrose.Launcher\Sucrose.Launcher.exe";

    #[test]
    fn replace_legacy_removes_the_csharp_token_and_adds_ours_in_one_write() {
        let mut store = Memory::new(&format!(r"C:\WINDOWS\system32\userinit.exe,{LEGACY},"));

        let exe = Path::new(r"C:\Users\someone\AppData\Local\Sucrose\App\sucrose.exe");
        assert_eq!(
            run_verb_with(ElevatedVerb::UserinitReplaceLegacy, true, exe, &mut store),
            EXIT_DONE
        );

        assert_eq!(
            store.value,
            r"C:\WINDOWS\system32\userinit.exe,C:\Users\someone\AppData\Local\Sucrose\App\sucrose.exe,"
        );
        // One backup of the original and one write: the C# token is never removed in a write of its own.
        assert_eq!(
            store.calls.iter().filter(|call| call.starts_with("write ")).count(),
            1,
            "{:?}",
            store.calls
        );
        assert_eq!(
            store.backup.as_deref(),
            Some(format!(r"C:\WINDOWS\system32\userinit.exe,{LEGACY},").as_str())
        );
    }

    #[test]
    fn replace_legacy_without_a_csharp_token_only_adds_ours() {
        assert_eq!(
            replace_legacy_token(DEFAULT, LEGACY, OURS),
            Ok(format!("{DEFAULT}{OURS},"))
        );
        // A value that already is the wanted one is returned as it is, so nothing is written for it.
        let done = format!("{DEFAULT}{OURS},");
        assert_eq!(replace_legacy_token(&done, LEGACY, OURS), Ok(done.clone()));
        // The C# token is compared with the forced .exe spelling and without quotes or case.
        let dll = LEGACY.replace(".exe", ".dll").to_uppercase();
        assert_eq!(
            replace_legacy_token(&format!("{DEFAULT}\"{dll}\","), LEGACY, OURS),
            Ok(done)
        );
        // No userinit.exe token: nothing is written; a path that cannot be a token is refused.
        assert_eq!(
            replace_legacy_token(r"C:\x\other.exe,", LEGACY, OURS),
            Err(UserinitError::NoUserinit)
        );
        assert_eq!(
            replace_legacy_token(DEFAULT, LEGACY, "a,b"),
            Err(UserinitError::BadPath)
        );
    }

    #[test]
    fn replace_legacy_keeps_every_other_token_and_the_trailing_comma() {
        let current = format!(r"C:\WINDOWS\system32\userinit.exe,C:\Tools\other.exe,{LEGACY},C:\Tools\last.exe,");
        assert_eq!(
            replace_legacy_token(&current, LEGACY, OURS),
            Ok(format!(
                r"C:\WINDOWS\system32\userinit.exe,C:\Tools\other.exe,C:\Tools\last.exe,{OURS},"
            ))
        );
        // Our own token already there: the C# one is only removed.
        let both = format!("{DEFAULT}{LEGACY},{OURS},");
        assert_eq!(
            replace_legacy_token(&both, LEGACY, OURS),
            Ok(format!("{DEFAULT}{OURS},"))
        );
    }

    #[test]
    fn replace_legacy_derives_the_launcher_from_the_service_beside_the_helper() {
        let exe = Path::new(r"D:\Apps\Sucrose\App\sucrose.exe");
        assert_eq!(
            legacy_launcher_of(exe).as_deref(),
            Some(r"D:\Apps\Sucrose\Sucrose.Launcher\Sucrose.Launcher.exe")
        );
        assert_eq!(legacy_launcher_of(Path::new("sucrose.exe")), None);
        assert_eq!(legacy_launcher_of(Path::new(r"App\sucrose.exe")), None);
    }

    /// The power overrides of a machine in memory: the names with an override, the names Sucrose recorded, and every call.
    #[derive(Default)]
    struct Overrides {
        overrides: Vec<String>,
        record: Vec<String>,
        calls: Vec<String>,
    }

    impl crate::power_override::OverrideStore for Overrides {
        fn existing(&mut self, name: &str) -> Result<bool, crate::power_override::OverrideError> {
            self.calls.push(format!("existing {name}"));
            Ok(self.overrides.iter().any(|known| known == name))
        }

        fn recorded(&mut self) -> Result<Vec<String>, crate::power_override::OverrideError> {
            self.calls.push("recorded".to_owned());
            Ok(self.record.clone())
        }

        fn set_override(&mut self, name: &str, _requests: &str) -> Result<(), crate::power_override::OverrideError> {
            self.calls.push(format!("set {name}"));
            Ok(())
        }

        fn clear_override(&mut self, name: &str) -> Result<(), crate::power_override::OverrideError> {
            self.calls.push(format!("clear {name}"));
            self.overrides.retain(|known| known != name);
            Ok(())
        }

        fn record(&mut self, name: &str, _requests: &str) -> Result<(), crate::power_override::OverrideError> {
            self.calls.push(format!("record {name}"));
            Ok(())
        }

        fn unrecord(&mut self, name: &str) -> Result<(), crate::power_override::OverrideError> {
            self.calls.push(format!("unrecord {name}"));
            self.record.retain(|known| known != name);
            Ok(())
        }

        fn remove_record_key_if_empty(&mut self) -> Result<(), crate::power_override::OverrideError> {
            self.calls.push("remove record key".to_owned());
            Ok(())
        }
    }

    /// The two machine keys in memory: every call, in order, and the key whose deletion fails.
    #[derive(Default)]
    struct Keys {
        calls: Vec<&'static str>,
        fail_backup: bool,
    }

    impl MachineKeyStore for Keys {
        fn delete_backup(&mut self) -> Result<(), UserinitError> {
            self.calls.push("backup");
            if self.fail_backup {
                return Err(UserinitError::Registry {
                    context: "fake",
                    code: 5,
                });
            }
            Ok(())
        }

        fn delete_root_if_empty(&mut self) -> Result<(), UserinitError> {
            self.calls.push("root");
            Ok(())
        }
    }

    #[test]
    fn uninstall_machine_also_removes_the_lock_screen() {
        use crate::lock_screen::{
            install_folder,
            tests::{Fake, pf},
        };

        let exe = Path::new(OURS);
        let mut userinit = Memory::new(&format!("{DEFAULT}{OURS},"));
        let mut overrides = Overrides::default();
        let mut keys = Keys::default();
        let mut lock = Fake::installed();
        let folder = install_folder(&pf());
        assert!(lock.provider.is_some() && lock.files.keys().any(|file| file.starts_with(&folder)));

        let code = uninstall_machine_with(true, exe, &mut userinit, &mut overrides, &mut keys, &mut lock);

        assert_eq!(code, EXIT_DONE, "{:?}", lock.calls);
        assert!(lock.provider.is_none(), "the provider keys are gone");
        assert!(
            !lock.files.keys().any(|file| file.starts_with(&folder)),
            "the install folder is gone: {:?}",
            lock.files.keys().collect::<Vec<_>>()
        );
        assert_eq!(keys.calls, ["backup", "root"], "the other steps ran too");
        assert_eq!(
            lock.calls.iter().position(|call| call == "remove_provider"),
            Some(0),
            "the keys go before the files: {:?}",
            lock.calls
        );
    }

    #[test]
    fn uninstall_machine_returns_the_lock_screens_failure_when_nothing_else_failed() {
        use crate::lock_screen::tests::Fake;

        let mut userinit = Memory::new(DEFAULT);
        let mut keys = Keys::default();
        let mut lock = Fake::installed();
        // A folder others can change is never walked with elevated rights.
        let folder = crate::lock_screen::install_folder(&crate::lock_screen::tests::pf());
        lock.folders.insert(folder, crate::lock_screen::FolderState::Untrusted);

        let code = uninstall_machine_with(
            true,
            Path::new(OURS),
            &mut userinit,
            &mut Overrides::default(),
            &mut keys,
            &mut lock,
        );

        assert_eq!(code, EXIT_REFUSED, "the first failure is the lock screen's");
        assert_eq!(keys.calls, ["backup", "root"], "the registry steps still ran");
    }

    #[test]
    fn uninstall_machine_removes_the_token_the_records_and_the_backup() {
        let exe = Path::new(OURS);
        let mut userinit = Memory::new(&format!("{DEFAULT}{LEGACY},{OURS},"));
        // Sucrose recorded the override of sucrose.exe; the one of msedgewebview2.exe is somebody else's.
        let mut overrides = Overrides {
            overrides: vec!["sucrose.exe".to_owned(), "msedgewebview2.exe".to_owned()],
            record: vec!["sucrose.exe".to_owned()],
            calls: Vec::new(),
        };
        let mut keys = Keys::default();

        let mut lock = crate::lock_screen::tests::Fake::new();
        let code = uninstall_machine_with(true, exe, &mut userinit, &mut overrides, &mut keys, &mut lock);

        assert_eq!(code, EXIT_DONE);
        assert_eq!(
            userinit.value,
            format!("{DEFAULT}{LEGACY},"),
            "our token is gone; the C# Launcher's stays, and so does userinit.exe"
        );
        assert_eq!(
            overrides.overrides,
            ["msedgewebview2.exe"],
            "only the recorded override is removed"
        );
        assert!(overrides.record.is_empty(), "and its record");
        assert_eq!(
            keys.calls,
            ["backup", "root"],
            "the backup key first, then the root when it is empty"
        );
    }

    #[test]
    fn uninstall_machine_tries_every_step_and_returns_the_first_failure() {
        let exe = Path::new(OURS);
        // A failing backup key: its code is returned, the overrides were still removed and the root is still tried.
        let mut userinit = Memory::new(&format!("{DEFAULT}{OURS},"));
        let mut overrides = Overrides {
            overrides: vec!["sucrose.exe".to_owned()],
            record: vec!["sucrose.exe".to_owned()],
            calls: Vec::new(),
        };
        let mut keys = Keys {
            fail_backup: true,
            ..Keys::default()
        };

        let mut lock = crate::lock_screen::tests::Fake::new();
        let code = uninstall_machine_with(true, exe, &mut userinit, &mut overrides, &mut keys, &mut lock);

        assert_eq!(code, EXIT_REGISTRY);
        assert!(overrides.overrides.is_empty());
        assert_eq!(keys.calls, ["backup", "root"]);
    }

    #[test]
    fn uninstall_machine_keeps_the_backup_when_the_token_could_not_be_removed() {
        let exe = Path::new(OURS);
        let mut userinit = Memory::new(&format!("{DEFAULT}{LEGACY},{OURS},"));
        userinit.read_back = Some(r"C:\other\userinit.exe,".to_owned());
        let mut overrides = Overrides {
            overrides: vec!["sucrose.exe".to_owned()],
            record: vec!["sucrose.exe".to_owned()],
            calls: Vec::new(),
        };
        let mut keys = Keys::default();

        let mut lock = crate::lock_screen::tests::Fake::new();
        let code = uninstall_machine_with(true, exe, &mut userinit, &mut overrides, &mut keys, &mut lock);

        assert_eq!(code, EXIT_NOT_KEPT, "the first failure is the token's");
        assert!(overrides.overrides.is_empty(), "the other steps are still tried");
        assert!(
            !keys.calls.contains(&"backup"),
            "the saved value is the way back, so it stays while the token may still be there: {:?}",
            keys.calls
        );
    }

    #[test]
    fn uninstall_machine_with_no_userinit_value_or_token_changes_nothing_there() {
        let exe = Path::new(OURS);
        let mut userinit = Memory::new(DEFAULT);
        let mut keys = Keys::default();

        let mut lock = crate::lock_screen::tests::Fake::new();
        let code = uninstall_machine_with(
            true,
            exe,
            &mut userinit,
            &mut Overrides::default(),
            &mut keys,
            &mut lock,
        );

        assert_eq!(code, EXIT_DONE);
        assert_eq!(
            userinit.calls,
            ["read"],
            "a value without our token is read and left as it is"
        );
        assert!(userinit.backup.is_none());
    }

    #[test]
    fn uninstall_machine_in_a_process_that_is_not_elevated_touches_nothing() {
        let mut userinit = Memory::new(&format!("{DEFAULT}{OURS},"));
        let mut overrides = Overrides::default();
        let mut keys = Keys::default();

        let mut lock = crate::lock_screen::tests::Fake::new();
        let code = uninstall_machine_with(
            false,
            Path::new(OURS),
            &mut userinit,
            &mut overrides,
            &mut keys,
            &mut lock,
        );

        assert_eq!(code, EXIT_NOT_ELEVATED);
        assert!(userinit.calls.is_empty() && overrides.calls.is_empty() && keys.calls.is_empty());
    }
}
