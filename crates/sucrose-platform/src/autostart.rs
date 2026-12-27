//! Starting Sucrose with the OS (TRAY-03, D-08, D-034).
//!
//! Sucrose writes its own start entry only when the user turns Normal startup on in the Portal: a Run value on Windows,
//! the login item inside `Sucrose.app` on macOS (else a LaunchAgent file in the user's folder, D-07, D-50) and an XDG
//! autostart file on Linux. The text of those entries is built by pure functions that run (and are tested) on every OS;
//! the code that touches the registry, the folders or the OS's login items sits behind [`enable_autostart`],
//! [`disable_autostart`] and [`autostart_state`]. Entries of the C# app are never written, renamed or removed (D-08).

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use crate::PlatformError;

/// The Windows Run value Sucrose's own start entry uses (D-034). The C# app uses "Sucrose", so both can exist.
pub const RUN_VALUE_NAME: &str = "Sucrose.Service";
/// The Windows scheduled task Scheduler startup registers (D-35). The C# app's own task is [`LEGACY_SCHEDULER_TASK`];
/// it is never written, changed or removed.
pub const SCHEDULER_TASK: &str = r"\Sucrose\Sucrose.Service";
/// The task of the C# app (Scheduler startup of the classic app). Only looked up by the check for C# start entries;
/// the task calls of this crate refuse it, like every name that is not Sucrose's own ([`scheduler_task_parts`]).
pub const LEGACY_SCHEDULER_TASK: &str = r"\Sucrose\Autorun for Sucrose";
/// The Run value of the C# app. Looked up by the check for C# start entries; only the setup's migration removes it (05-85).
pub const LEGACY_RUN_VALUE: &str = "Sucrose";
/// What a test puts after [`SCHEDULER_TASK`], followed by its process id, to get a task of its own next to the real one.
const SCHEDULER_TEST_MARK: &str = ".Test-";
/// The description Sucrose's task carries, the legacy one.
pub const SCHEDULER_TASK_DESCRIPTION: &str = "Sucrose Wallpaper Engine";
/// The label of the macOS LaunchAgent file in the user's folder (D-034).
pub const LAUNCH_AGENT_LABEL: &str = "dev.sucrose.Sucrose";
/// The label of the LaunchAgent inside `Sucrose.app` (D-079). It is not [`LAUNCH_AGENT_LABEL`]: macOS keeps one
/// background task record per label, so with one label for both the file would turn the record of an unregistered item on
/// again, and `SMAppService` would call the item enabled because of the file.
pub const BUNDLED_AGENT_LABEL: &str = "dev.sucrose.Sucrose.login";
/// The bundle identifier of `Sucrose.app`. A LaunchAgent file names it (`AssociatedBundleIdentifiers`), so that macOS
/// counts a Sucrose the file started as the app, with the permissions the person gave the app.
pub const APP_BUNDLE_ID: &str = "dev.sucrose.Sucrose";
/// The file of the LaunchAgent inside `Sucrose.app` (`Contents/Library/LaunchAgents`), named after its label.
pub const BUNDLED_AGENT_FILE: &str = "dev.sucrose.Sucrose.login.plist";
/// The one argument of the start at login on macOS, `sucrose --login` (06-CONTEXT D-52 item 4).
pub const LOGIN_FLAG: &str = "--login";
/// The argument of the Sucrose a login start starts when none runs, on macOS: that start entry works, so the service
/// leaves a LaunchAgent file where it is and does not go back from it to the login item.
pub const FROM_LOGIN_FLAG: &str = "--from-login";
/// The line of a LaunchAgent file that stands in for a login item macOS did not start (D-079). The entry is the same
/// with and without it.
const STAND_IN_MARK: &str =
    "<!-- Sucrose: macOS did not start the login item inside the app, this file stands in for it. -->\n";
/// Whether a start entry that the OS turned off right after it was written stays: on macOS a new login item can wait for
/// the person's approval in System Settings, and it is kept and shown as turned off (D-19). On Windows such an entry is
/// taken back.
pub const OFF_ENTRY_STAYS: bool = cfg!(target_os = "macos");
/// The file name of the XDG autostart entry (D-034).
pub const DESKTOP_FILE_NAME: &str = "sucrose.desktop";
/// The name the desktop entry shows.
const DESKTOP_ENTRY_NAME: &str = "Sucrose";

/// What the OS says about Sucrose's start entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AutostartState {
    /// Sucrose's own entry for this executable exists.
    pub entry_present: bool,
    /// The OS turned the entry off (Task Manager's Startup apps) or holds it back until the person allows it (System
    /// Settings, Login Items on macOS).
    pub disabled_by_os: bool,
    /// An entry of the C# app exists. [`autostart_state`] never looks for it; see [`legacy_entry`].
    pub legacy_entry: bool,
}

/// Where an entry lives as a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A macOS LaunchAgent plist under `~/Library/LaunchAgents`.
    LaunchAgent,
    /// A Linux XDG autostart file under `$XDG_CONFIG_HOME/autostart`.
    Desktop,
}

fn unusable(message: &str) -> PlatformError {
    PlatformError::Failed {
        context: "startup entry",
        message: message.to_owned(),
    }
}

/// The text of `exe`, or why it cannot go into an entry: it must be valid Unicode, not empty and free of control
/// characters (a newline would start another line of a file entry).
fn exe_text(exe: &Path) -> Result<&str, PlatformError> {
    let text = exe
        .to_str()
        .ok_or_else(|| unusable("the executable path is not valid Unicode"))?;
    if text.is_empty() {
        return Err(unusable("the executable path is empty"));
    }
    if text.chars().any(char::is_control) {
        return Err(unusable("the executable path has a control character"));
    }
    Ok(text)
}

/// `text` without the verbatim prefix (two backslashes, a question mark and a backslash) that Windows puts before a
/// drive path.
fn without_verbatim_prefix(text: &str) -> &str {
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest,
        _ => text,
    }
}

/// The folder and the task name of a task path this crate may write, read or remove. Exactly two shapes pass:
/// [`SCHEDULER_TASK`] itself, character for character, and that name followed by `.Test-` and digits (the task the
/// real-machine test registers under its process id). Every other name is refused, so the task of the C# app cannot
/// be reached in any spelling the Task Scheduler might take for it (another case, a trailing space or dot, a doubled or
/// a forward slash, a path that climbs out of a folder): nothing has to be known about how the Task Scheduler
/// normalises names, because no name but Sucrose's own gets to it (D-35, T-05-16).
pub fn scheduler_task_parts(name: &str) -> Result<(&str, &str), PlatformError> {
    let test_id = name
        .strip_prefix(SCHEDULER_TASK)
        .and_then(|rest| rest.strip_prefix(SCHEDULER_TEST_MARK));
    let own = name == SCHEDULER_TASK
        || test_id.is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()));
    if !own {
        return Err(unusable("only Sucrose's own startup task is written, read or removed"));
    }
    // An accepted name is the constant with at most a suffix that holds no backslash: the last one ends the folder.
    name.rsplit_once('\\')
        .ok_or_else(|| unusable("the task name has no folder"))
}

/// The path of `exe` as the task's action holds it: valid Unicode, not empty, free of control characters, without the
/// verbatim prefix, and without a double quote (the action path is one program, never a command line).
pub fn scheduler_exe_text(exe: &Path) -> Result<&str, PlatformError> {
    let text = without_verbatim_prefix(exe_text(exe)?);
    if text.contains('"') {
        return Err(unusable("the executable path has a double quote"));
    }
    Ok(text)
}

/// Whether the action path `found` in a task starts `exe`: the same path, ignoring case, with or without the quotes
/// the Task Scheduler UI adds.
pub fn scheduler_action_matches(found: &str, exe: &Path) -> bool {
    let Ok(expected) = scheduler_exe_text(exe) else {
        return false;
    };
    let found = found.trim();
    let found = found
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(found);
    found.eq_ignore_ascii_case(expected)
}

/// The data of the Run value for `exe`: the path in double quotes and nothing after it. A path that holds a double
/// quote is refused, because the shell would read the rest as arguments.
pub fn run_value_data(exe: &Path) -> Result<String, PlatformError> {
    let text = without_verbatim_prefix(exe_text(exe)?);
    if text.contains('"') {
        return Err(unusable("the executable path has a double quote"));
    }
    Ok(format!("\"{text}\""))
}

/// Whether the bytes of a StartupApproved value say Task Manager turned the entry off. The first byte tells: 0x02 and
/// 0x06 are enabled, 0x03 and 0x07 disabled; a missing value (no bytes) is enabled.
pub fn disabled_by_os(bytes: &[u8]) -> bool {
    matches!(bytes.first(), Some(0x03 | 0x07))
}

/// `text` with the characters XML reserves in text replaced.
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// The lines of a LaunchAgent file that name the app it belongs to.
fn app_association() -> String {
    format!("\t<key>AssociatedBundleIdentifiers</key>\n\t<string>{APP_BUNDLE_ID}</string>\n")
}

/// The LaunchAgent that starts `exe` with `args` in a graphical session when the user logs in: the file written to
/// `~/Library/LaunchAgents`. It names [`APP_BUNDLE_ID`] as the app it belongs to. `AbandonProcessGroup` keeps launchd
/// from ending what that start leaves running, as in [`bundled_agent_plist`].
pub fn launch_agent_plist(label: &str, exe: &str, args: &[&str]) -> String {
    let (label, exe) = (xml_escape(label), xml_escape(exe));
    let args: String = args
        .iter()
        .map(|arg| format!("\t\t<string>{}</string>\n", xml_escape(arg)))
        .collect();
    let association = app_association();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>Label</key>\n\
\t<string>{label}</string>\n\
{association}\
\t<key>ProgramArguments</key>\n\
\t<array>\n\
\t\t<string>{exe}</string>\n\
{args}\
\t</array>\n\
\t<key>RunAtLoad</key>\n\
\t<true/>\n\
\t<key>AbandonProcessGroup</key>\n\
\t<true/>\n\
\t<key>LimitLoadToSessionType</key>\n\
\t<string>Aqua</string>\n\
\t<key>ProcessType</key>\n\
\t<string>Interactive</string>\n\
</dict>\n\
</plist>\n"
    )
}

/// The LaunchAgent `Sucrose.app` carries ([`BUNDLED_AGENT_FILE`]): the program is named inside the bundle, so it follows the
/// app wherever it is moved. It starts `sucrose --login` in a graphical session, and `AbandonProcessGroup` keeps launchd
/// from ending what that start leaves running.
pub fn bundled_agent_plist(label: &str) -> String {
    let label = xml_escape(label);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>Label</key>\n\
\t<string>{label}</string>\n\
\t<key>BundleProgram</key>\n\
\t<string>Contents/MacOS/sucrose</string>\n\
\t<key>ProgramArguments</key>\n\
\t<array>\n\
\t\t<string>sucrose</string>\n\
\t\t<string>{LOGIN_FLAG}</string>\n\
\t</array>\n\
\t<key>RunAtLoad</key>\n\
\t<true/>\n\
\t<key>AbandonProcessGroup</key>\n\
\t<true/>\n\
\t<key>LimitLoadToSessionType</key>\n\
\t<string>Aqua</string>\n\
\t<key>ProcessType</key>\n\
\t<string>Interactive</string>\n\
</dict>\n\
</plist>\n"
    )
}

/// The characters that make a Desktop Entry `Exec` argument need double quotes.
const EXEC_RESERVED: &str = " \t\n\"'\\><~|&;$*?#()\u{60}";

/// `text` as one `Exec` argument of a Desktop Entry: `%` doubled (it starts a field code), the argument quoted when
/// it holds a reserved character with quote, backtick, dollar sign and backslash escaped inside the quotes, and then the string
/// rule of the file format applied on top (every backslash doubled, line breaks and tabs written as escapes), so no
/// character of a path can start another line of the file.
fn exec_argument(text: &str) -> String {
    let text = text.replace('%', "%%");
    let quoted = if text.chars().any(|c| EXEC_RESERVED.contains(c)) {
        let mut out = String::with_capacity(text.len() + 2);
        out.push('"');
        for c in text.chars() {
            if matches!(c, '"' | '\u{60}' | '$' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    } else {
        text
    };
    string_value(&quoted)
}

/// `text` as a value of type string in a Desktop Entry file.
fn string_value(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

/// The XDG autostart entry that starts `exe` with no arguments when the user logs in.
pub fn desktop_entry(name: &str, exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        string_value(name),
        exec_argument(exe)
    )
}

/// The folder that holds the `autostart` folder: `xdg` (`XDG_CONFIG_HOME`) when it is an absolute path, else
/// `.config` under `home`. The XDG rules say a relative value is invalid and must be ignored.
pub fn config_dir_from(xdg: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    if let Some(xdg) = xdg.map(Path::new).filter(|path| path.is_absolute()) {
        return Some(xdg.to_path_buf());
    }
    home.filter(|home| !home.is_empty())
        .map(|home| Path::new(home).join(".config"))
}

/// The text of an entry file for `exe`.
pub fn entry_text(kind: EntryKind, exe: &Path) -> Result<String, PlatformError> {
    let text = exe_text(exe)?;
    Ok(match kind {
        EntryKind::LaunchAgent => launch_agent_plist(LAUNCH_AGENT_LABEL, text, &[LOGIN_FLAG]),
        EntryKind::Desktop => desktop_entry(DESKTOP_ENTRY_NAME, text),
    })
}

/// The path of an entry file: `base` is the user's home folder for a LaunchAgent and the config folder (see
/// [`config_dir_from`]) for a desktop entry.
pub fn entry_path(kind: EntryKind, base: &Path) -> PathBuf {
    match kind {
        EntryKind::LaunchAgent => base
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{LAUNCH_AGENT_LABEL}.plist")),
        EntryKind::Desktop => base.join("autostart").join(DESKTOP_FILE_NAME),
    }
}

fn io_failure(context: &'static str, error: &std::io::Error) -> PlatformError {
    // The text names no path: callers log it.
    PlatformError::Failed {
        context,
        message: error.kind().to_string(),
    }
}

/// Writes Sucrose's own entry file for `exe` (the folders are created), through a temporary file in the same folder
/// so a reader never sees half of it.
pub fn write_entry(kind: EntryKind, base: &Path, exe: &Path) -> Result<(), PlatformError> {
    write_entry_text(kind, base, &entry_text(kind, exe)?)
}

/// Writes the LaunchAgent file for `exe` as the stand-in for a login item macOS did not start: the same entry with a
/// line that says so ([`entry_stands_in`]).
pub fn write_stand_in_entry(base: &Path, exe: &Path) -> Result<(), PlatformError> {
    let text = entry_text(EntryKind::LaunchAgent, exe)?.replacen("<plist", &format!("{STAND_IN_MARK}<plist"), 1);
    write_entry_text(EntryKind::LaunchAgent, base, &text)
}

/// Whether the LaunchAgent file below `base` stands in for a login item macOS did not start.
pub fn entry_stands_in(base: &Path) -> bool {
    std::fs::read_to_string(entry_path(EntryKind::LaunchAgent, base)).is_ok_and(|text| text.contains(STAND_IN_MARK))
}

/// Writes `text` to the entry file of `kind` below `base`.
fn write_entry_text(kind: EntryKind, base: &Path, text: &str) -> Result<(), PlatformError> {
    let path = entry_path(kind, base);
    let folder = path.parent().ok_or_else(|| unusable("the entry has no folder"))?;
    std::fs::create_dir_all(folder).map_err(|error| io_failure("creating the startup folder", &error))?;
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, text).map_err(|error| io_failure("writing the startup entry", &error))?;
    std::fs::rename(&temporary, &path).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        io_failure("writing the startup entry", &error)
    })
}

/// Removes Sucrose's own entry file and nothing else; a missing file is success.
pub fn remove_entry(kind: EntryKind, base: &Path) -> Result<(), PlatformError> {
    match std::fs::remove_file(entry_path(kind, base)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_failure("removing the startup entry", &error)),
    }
}

/// `text` without what two files of one entry may differ in: the stand-in line, which starts the same program the same
/// way, and the lines that name the app, which a file written before them lacks (it gets them when the startup setting
/// is saved again).
fn comparable(text: &str) -> String {
    text.replacen(STAND_IN_MARK, "", 1).replacen(&app_association(), "", 1)
}

/// What an entry file says: present when it exists and starts `exe`. Files carry no "turned off by the OS" flag.
pub fn entry_state(kind: EntryKind, base: &Path, exe: &Path) -> AutostartState {
    let Ok(expected) = entry_text(kind, exe) else {
        return AutostartState::default();
    };
    let expected = comparable(&expected);
    let entry_present =
        std::fs::read_to_string(entry_path(kind, base)).is_ok_and(|found| comparable(&found) == expected);
    AutostartState {
        entry_present,
        ..AutostartState::default()
    }
}

/// Turns Sucrose's own start entry on for `exe` (the running service's own path, never text from a client). On macOS
/// that is the login item inside the app when macOS accepts it, else the file; from a disk image or a temporary copy of
/// the app, and while `SUCROSE_DATA_DIR` is set, nothing is made and this fails. A call can take long there, so it
/// belongs on a worker.
pub fn enable_autostart(exe: &Path) -> Result<(), PlatformError> {
    crate::imp::enable_autostart(exe)
}

/// Turns Sucrose's own start entry off. Only Sucrose's own entry is removed; a missing one is success.
pub fn disable_autostart() -> Result<(), PlatformError> {
    crate::imp::disable_autostart()
}

/// The state of Sucrose's own start entry for `exe`. Cheap: it never looks for the C# entry, so
/// [`AutostartState::legacy_entry`] is false; ask [`legacy_entry`] for that.
pub fn autostart_state(exe: &Path) -> AutostartState {
    crate::imp::autostart_state(exe)
}

/// macOS, at the service's start: removes a LaunchAgent file that stands beside a registered login item and, while
/// Normal startup is stored (`normal_stored`), goes back from the file to the item when macOS takes it now, or writes
/// again a file whose program is gone (a moved or renamed app). Does nothing while `SUCROSE_DATA_DIR` is set. A call can
/// take long, so it belongs on a worker. Does nothing on Windows and Linux.
pub fn repair_autostart(exe: &Path, normal_stored: bool) {
    #[cfg(target_os = "macos")]
    crate::imp::repair_autostart(exe, normal_stored);
    #[cfg(not(target_os = "macos"))]
    let _ = (exe, normal_stored);
}

/// macOS: whether a login item was newly registered since the last call and macOS called it enabled. Registering it
/// starts `sucrose --login` at once, so the caller can tell an item that starts nothing. `false` on Windows and Linux.
pub fn login_item_newly_registered() -> bool {
    #[cfg(target_os = "macos")]
    return crate::imp::take_new_login_item();
    #[cfg(not(target_os = "macos"))]
    false
}

/// macOS: takes the login item inside the app back and writes the LaunchAgent file in its place, for an item macOS
/// called enabled and did not start. Does nothing when the item is not enabled any more, and nothing on Windows and
/// Linux. A call can take long, so it belongs on a worker.
///
/// # Errors
/// When macOS does not unregister the item or the file cannot be written.
pub fn replace_login_item_with_file(exe: &Path) -> Result<(), PlatformError> {
    #[cfg(target_os = "macos")]
    return crate::imp::replace_item_with_file(exe);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = exe;
        Ok(())
    }
}

/// Registers the scheduled task `name` for the current user: it starts `exe`, with no arguments and its folder as
/// working directory, when the user signs in. Writing it again updates it. `name` is [`SCHEDULER_TASK`]; any name
/// [`scheduler_task_parts`] refuses fails here, in the removal and in the reads before the Task Scheduler is asked.
/// Where the OS has no Task Scheduler this fails with [`PlatformError::Unsupported`] (see
/// [`crate::Capabilities::scheduler_startup`]).
pub fn enable_scheduler_task(name: &str, exe: &Path) -> Result<(), PlatformError> {
    crate::current().enable_scheduler_task(name, exe)
}

/// Removes the scheduled task `name` and nothing else (never its folder); a missing task is success.
pub fn disable_scheduler_task(name: &str) -> Result<(), PlatformError> {
    crate::current().disable_scheduler_task(name)
}

/// The state of the scheduled task `name` for `exe`: present when it exists and starts `exe`, disabled by the OS when
/// the task is turned off in the Task Scheduler (Task Manager's Startup apps list the Run value, never a task).
/// [`AutostartState::legacy_entry`] is false.
pub fn scheduler_task_state(name: &str, exe: &Path) -> AutostartState {
    crate::current().scheduler_task_state(name, exe)
}

/// Whether the scheduled task `name` exists, whatever executable it starts: `Ok(false)` for a missing task or folder
/// and where the OS has no Task Scheduler, an error when the Task Scheduler cannot be asked. [`scheduler_task_state`]
/// counts a task it cannot read as absent; this is the read for "is the task gone".
pub fn scheduler_task_exists(name: &str) -> Result<bool, PlatformError> {
    crate::current().scheduler_task_exists(name)
}

/// Runs the verb of Sucrose's own executable elevated through the OS's own prompt (Priority startup, D-36); see
/// [`crate::Platform::run_elevated`].
///
/// # Errors
/// What [`crate::Platform::run_elevated`] reports.
pub fn run_elevated(verb: crate::ElevatedVerb) -> Result<(), crate::ElevateError> {
    crate::current().run_elevated(verb)
}

/// Whether Sucrose's own path is a token of the machine-wide Userinit value (Priority startup): read without elevation,
/// absent when the value cannot be read and on every OS without one.
pub fn userinit_state(exe: &Path) -> AutostartState {
    crate::current().userinit_state(exe)
}

/// Whether Sucrose's own path is a token of the machine-wide Userinit value, with "cannot say" kept apart from "not
/// there": `Ok(false)` on every OS without such a value, for a missing value and for one that is not a plain string;
/// see [`crate::Platform::userinit_exists`]. [`userinit_state`] counts a value it cannot read as absent; this is the
/// read for "is the token gone".
///
/// # Errors
/// The read itself failed (access denied or another registry error).
pub fn userinit_exists(exe: &Path) -> Result<bool, PlatformError> {
    crate::current().userinit_exists(exe)
}

/// Whether the C# app has a start entry (the Run value "Sucrose" or its scheduled task) on Windows; false elsewhere.
/// Read-only, and it may start a short-lived process, so the caller runs it off the UI thread and only when asked.
pub fn legacy_entry() -> bool {
    crate::imp::legacy_entry()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_item_inside_the_app_and_the_file_have_labels_of_their_own() {
        // macOS keeps one background task record per label: with one label the file would speak for the item.
        let label_of = |plist: &str| {
            let (_, rest) = plist.split_once("<key>Label</key>\n\t<string>").expect("a label");
            rest.split_once("</string>").expect("its end").0.to_owned()
        };
        let exe = Path::new("/Applications/Sucrose.app/Contents/MacOS/sucrose");
        let file = entry_text(EntryKind::LaunchAgent, exe).expect("a usable path");

        assert_eq!(label_of(&file), LAUNCH_AGENT_LABEL);
        assert_eq!(label_of(&bundled_agent_plist(BUNDLED_AGENT_LABEL)), BUNDLED_AGENT_LABEL);
        assert_ne!(BUNDLED_AGENT_LABEL, LAUNCH_AGENT_LABEL);
        assert_ne!(BUNDLED_AGENT_FILE, format!("{LAUNCH_AGENT_LABEL}.plist"));
    }

    /// A folder of its own below the temporary folder, removed when dropped.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_login_file_names_the_app_it_belongs_to() {
        let named = "\t<key>AssociatedBundleIdentifiers</key>\n\t<string>dev.sucrose.Sucrose</string>\n";
        let exe = Path::new("/Applications/Sucrose.app/Contents/MacOS/sucrose");
        let other = Path::new("/Applications/Other.app/Contents/MacOS/sucrose");
        let file = entry_text(EntryKind::LaunchAgent, exe).expect("a usable path");

        assert_eq!(file.matches(named).count(), 1, "{file}");
        assert_eq!(file.matches("AssociatedBundleIdentifiers").count(), 1, "{file}");
        assert!(
            !bundled_agent_plist(BUNDLED_AGENT_LABEL).contains("AssociatedBundleIdentifiers"),
            "the agent inside the app belongs to it already"
        );

        // A file written before the key is still the entry, also one that stands in for the login item.
        let scratch = Scratch(std::env::temp_dir().join(format!("sucrose-autostart-named-{}", std::process::id())));
        let older = file.replacen(named, "", 1);
        let stand_in = older.replacen("<plist", &format!("{STAND_IN_MARK}<plist"), 1);
        for (what, text) in [("plain", &older), ("stand-in", &stand_in), ("new", &file)] {
            write_entry_text(EntryKind::LaunchAgent, &scratch.0, text).expect("written");
            let found = |exe| entry_state(EntryKind::LaunchAgent, &scratch.0, exe).entry_present;
            assert!(found(exe), "{what}: the entry of this program");
            assert!(!found(other), "{what}: not the entry of another program");
        }
    }

    #[test]
    fn the_bundled_agent_names_the_program_inside_the_bundle_and_the_login_flag() {
        assert_eq!(BUNDLED_AGENT_FILE, format!("{BUNDLED_AGENT_LABEL}.plist"));
        let plist = bundled_agent_plist(BUNDLED_AGENT_LABEL);
        for entry in [
            "<key>Label</key>\n\t<string>dev.sucrose.Sucrose.login</string>",
            "<key>BundleProgram</key>\n\t<string>Contents/MacOS/sucrose</string>",
            "<key>ProgramArguments</key>\n\t<array>\n\t\t<string>sucrose</string>\n\t\t<string>--login</string>\n\t</array>",
            "<key>RunAtLoad</key>\n\t<true/>",
            "<key>AbandonProcessGroup</key>\n\t<true/>",
            "<key>LimitLoadToSessionType</key>\n\t<string>Aqua</string>",
            "<key>ProcessType</key>\n\t<string>Interactive</string>",
        ] {
            assert!(plist.contains(entry), "{entry}");
        }
        assert!(!plist.contains("KeepAlive"), "a Sucrose that was closed stays closed");
        assert!(bundled_agent_plist("a<b").contains("<string>a&lt;b</string>"));
    }
}
