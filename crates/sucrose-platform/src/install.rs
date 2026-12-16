//! The OS calls of the installer and the uninstaller (SVC-04, 05-85): shortcuts, the Apps and features entry, the known
//! folders of the install, processes by image path, GPU-preference values by folder, the two start entries of the C# app and
//! a delete after exit. Only the setup (and its elevated helper) calls them; no other program of Sucrose does, and the Portal
//! never touches an entry of the C# app (Phase 3 D-08, D-05). The rules that decide *what* is touched are pure functions
//! here and run (and are tested) on every OS; the calls that reach the OS sit in the Windows module and are Windows only
//! (D-002): everywhere else they report [`PlatformError::Unsupported`], and the two reads of the C# entries answer that
//! there is none.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use crate::PlatformError;

#[cfg(target_os = "windows")]
use crate::os_windows::install as sys;
#[cfg(not(target_os = "windows"))]
use crate::unsupported::install as sys;

/// The one registry key of the Apps and features entry, under HKCU. Every call of this module that reaches the registry names this
/// constant and no other key, so no caller can name another one.
pub const UNINSTALL_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose";

/// The file name of the Desktop and Start Menu shortcut, the legacy one.
pub const SHORTCUT_NAME: &str = "Sucrose Wallpaper Engine.lnk";

/// The name the Apps and features entry shows (the legacy `DisplayName`).
pub const DISPLAY_NAME: &str = "Sucrose Wallpaper Engine";

/// The publisher of the entry (legacy `Publisher` and `PublisherName`).
pub const PUBLISHER: &str = "Taiizor";

/// The contact of the entry (legacy `Contact`).
pub const CONTACT: &str = "taiizor@vegalya.com";

/// The address of the entry (legacy `URLInfoAbout` and `URLUpdateInfo`).
pub const PROJECT_URL: &str = "https://github.com/Taiizor/Sucrose";

/// The comment of the entry (legacy `Comments`).
pub const COMMENTS: &str = "Sucrose Wallpaper Engine is a versatile wallpaper engine that brings life to your desktop with a wide range of interactive wallpapers.";

/// The argument that starts the setup in uninstall mode. In the Rust setup `-s` alone is the silent install flag (D-06), so
/// both uninstall strings name this mode.
pub const UNINSTALL_ARGUMENT: &str = "--uninstall";

/// The folders the installer works in, from the OS's own list of known folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallFolders {
    /// `%LocalAppData%`: the install lives in its `Sucrose` folder.
    pub local_app_data: PathBuf,
    /// The Desktop folder (shortcut).
    pub desktop: PathBuf,
    /// The Start Menu `Programs` folder (shortcut).
    pub programs: PathBuf,
}

/// One value of the Apps and features entry, in the type the legacy installer wrote it (REG_SZ or REG_DWORD).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UninstallValue {
    /// A REG_SZ value.
    Text(String),
    /// A REG_DWORD value.
    Dword(u32),
}

/// What the Apps and features entry is made of; [`UninstallValues::entries`] turns it into the legacy values of
/// `docs/legacy/services.md` section 9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallValues {
    /// The version of the installed Sucrose (`DisplayVersion` and `BundleVersion`).
    pub display_version: String,
    /// The setup executable the uninstall strings start.
    pub setup_path: PathBuf,
    /// The install folder (`InstallLocation`).
    pub install_location: PathBuf,
    /// The file whose icon the entry shows (`DisplayIcon`).
    pub display_icon: PathBuf,
    /// The size of the install in KB (`EstimatedSize`).
    pub estimated_size_kb: u32,
}

/// What a read of the Apps and features entry found; a missing value is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UninstallEntry {
    /// `DisplayVersion`.
    pub display_version: Option<String>,
    /// `InstallLocation`.
    pub install_location: Option<String>,
    /// `UninstallString`.
    pub uninstall_string: Option<String>,
    /// `DisplayIcon`.
    pub display_icon: Option<String>,
}

/// A process found by its image path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    /// The process id.
    pub pid: u32,
    /// The full path of the executable the process runs.
    pub image: PathBuf,
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy())
}

impl UninstallValues {
    /// The values of the entry, by their legacy names and types. `UninstallString` is the quoted setup path plus
    /// ` --uninstall`; `QuietUninstallString` is the quoted setup path plus ` --uninstall -s`, so Apps and features
    /// never starts an install (`-s` alone is the silent install flag of the Rust setup, D-06).
    #[must_use]
    pub fn entries(&self) -> Vec<(&'static str, UninstallValue)> {
        let text = |value: &str| UninstallValue::Text(value.to_owned());
        let path = |value: &Path| UninstallValue::Text(value.to_string_lossy().into_owned());
        let setup = quoted(&self.setup_path);
        vec![
            ("NoModify", UninstallValue::Dword(1)),
            ("NoRepair", UninstallValue::Dword(1)),
            ("Contact", text(CONTACT)),
            ("DisplayName", text(DISPLAY_NAME)),
            ("URLInfoAbout", text(PROJECT_URL)),
            ("EstimatedSize", UninstallValue::Dword(self.estimated_size_kb)),
            ("URLUpdateInfo", text(PROJECT_URL)),
            ("Publisher", text(PUBLISHER)),
            ("Comments", text(COMMENTS)),
            ("DisplayIcon", path(&self.display_icon)),
            ("BundleVersion", text(&self.display_version)),
            ("DisplayVersion", text(&self.display_version)),
            ("PublisherName", text(PUBLISHER)),
            (
                "UninstallString",
                UninstallValue::Text(format!("{setup} {UNINSTALL_ARGUMENT}")),
            ),
            ("InstallLocation", path(&self.install_location)),
            (
                "QuietUninstallString",
                UninstallValue::Text(format!("{setup} {UNINSTALL_ARGUMENT} -s")),
            ),
        ]
    }
}

/// `text` as the rules of this module compare paths: `/` as `\`, no verbatim prefix, no trailing separator, lower case (the
/// file system and the registry value names do not tell letter case apart).
fn normalized(text: &str) -> String {
    let swapped = text.replace('/', "\\");
    let bare = swapped
        .strip_prefix(r"\\?\")
        .filter(|rest| rest.as_bytes().get(1) == Some(&b':'))
        .unwrap_or(&swapped);
    bare.trim_end_matches('\\').to_lowercase()
}

/// Whether the path `path` lies inside the folder `prefix`: it starts with the whole folder name followed by a
/// path separator, compared without regard to letter case and with `/` taken as `\`. `C:\A\Sucrose2\x.exe` is not under
/// `C:\A\Sucrose`, the folder itself is not under itself, a path with a `..` part is never under anything, and a
/// prefix that is empty or a drive root alone chooses nothing.
#[must_use]
pub fn is_under(path: &str, prefix: &str) -> bool {
    let prefix = normalized(prefix);
    // An empty prefix and a bare drive letter hold no separator: they would choose everything on the drive.
    if !prefix.contains('\\') || has_dot_dot(&prefix) {
        return false;
    }
    let path = normalized(path);
    if has_dot_dot(&path) {
        return false;
    }
    path.strip_prefix(prefix.as_str())
        .is_some_and(|rest| rest.starts_with('\\'))
}

fn has_dot_dot(normalized_path: &str) -> bool {
    normalized_path.split('\\').any(|part| part == "..")
}

/// Whether `link` names a shortcut file (`.lnk`): the only kind of file [`remove_shortcut`] deletes.
fn is_shortcut_path(link: &Path) -> bool {
    link.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"))
}

/// Makes the shortcut file `link` (replacing one that exists) that starts `target` from its own folder and shows the icon of
/// `icon`. The folder of `link` exists already.
///
/// # Errors
/// A path that is not absolute or a link that is no `.lnk` file; an OS error; [`PlatformError::Unsupported`] off Windows.
pub fn create_shortcut(link: &Path, target: &Path, icon: &Path) -> Result<(), PlatformError> {
    if !is_shortcut_path(link) {
        return Err(refused("the shortcut file name does not end in .lnk"));
    }
    sys::create_shortcut(link, target, icon)
}

/// The path the shortcut file `link` starts.
///
/// # Errors
/// An OS error (a missing or damaged file included); [`PlatformError::Unsupported`] off Windows.
pub fn shortcut_target(link: &Path) -> Result<PathBuf, PlatformError> {
    sys::shortcut_target(link)
}

/// Deletes the shortcut file `link`; a missing file is success. Only a `.lnk` file is ever deleted.
///
/// # Errors
/// A path that is no `.lnk` file; an OS error; [`PlatformError::Unsupported`] off Windows.
pub fn remove_shortcut(link: &Path) -> Result<(), PlatformError> {
    if !is_shortcut_path(link) {
        return Err(refused("the shortcut file name does not end in .lnk"));
    }
    sys::remove_shortcut(link)
}

fn refused(message: &str) -> PlatformError {
    PlatformError::Failed {
        context: "installing",
        message: message.to_owned(),
    }
}

/// The three folders of the install (known folders; only the paths are read).
///
/// # Errors
/// The OS names no such folder; [`PlatformError::Unsupported`] off Windows.
pub fn install_folders() -> Result<InstallFolders, PlatformError> {
    sys::install_folders()
}

/// Writes the Apps and features entry [`UNINSTALL_SUBKEY`] with the legacy values of `values`.
///
/// # Errors
/// An OS error; [`PlatformError::Unsupported`] off Windows.
pub fn write_uninstall_entry(values: &UninstallValues) -> Result<(), PlatformError> {
    sys::write_uninstall_entry(values)
}

/// Reads the Apps and features entry [`UNINSTALL_SUBKEY`]; `None` when it does not exist.
///
/// # Errors
/// The registry cannot be read; [`PlatformError::Unsupported`] off Windows.
pub fn read_uninstall_entry() -> Result<Option<UninstallEntry>, PlatformError> {
    sys::read_uninstall_entry()
}

/// Deletes the Apps and features entry [`UNINSTALL_SUBKEY`] and nothing else; a missing entry is success.
///
/// # Errors
/// An OS error; [`PlatformError::Unsupported`] off Windows.
pub fn remove_uninstall_entry() -> Result<(), PlatformError> {
    sys::remove_uninstall_entry()
}

/// The processes whose executable lies inside `folder` ([`is_under`] on the full image path), never found by name, so the
/// Rust installer (named `Sucrose_Bundle_...`) is not one of them. The calling process is never listed. A process whose image
/// path the OS does not let this one read is left out.
///
/// # Errors
/// The folder is empty or not absolute; the process list cannot be read; [`PlatformError::Unsupported`] off Windows.
pub fn processes_under(folder: &Path) -> Result<Vec<ProcessInfo>, PlatformError> {
    sys::processes_under(folder)
}

/// Ends the process `pid` (the caller got it from [`processes_under`]). The calling process is never ended.
///
/// # Errors
/// The pid is this process; the OS refused; [`PlatformError::Unsupported`] off Windows.
pub fn terminate(pid: u32) -> Result<(), PlatformError> {
    sys::terminate(pid)
}

/// Waits until every process of `pids` has ended, at most `timeout`; `true` when they all are gone.
///
/// # Errors
/// [`PlatformError::Unsupported`] off Windows.
pub fn wait_gone(pids: &[u32], timeout: Duration) -> Result<bool, PlatformError> {
    sys::wait_gone(pids, timeout)
}

/// Deletes every value of the GPU preference key (Settings > Display > Graphics, `HKCU`) whose name lies inside the
/// folder `prefix` ([`is_under`]) and returns the names it deleted; a value of another folder is never touched. Only the setup
/// calls this (D-10).
///
/// # Errors
/// An OS error; [`PlatformError::Unsupported`] off Windows.
pub fn remove_gpu_preferences_under(prefix: &Path) -> Result<Vec<String>, PlatformError> {
    sys::remove_gpu_preferences_under(prefix)
}

/// Deletes the Run value `Sucrose` of the C# app and its Task Manager flag; a missing value is success. Only the setup calls
/// this (D-05, Phase 3 D-08).
///
/// # Errors
/// An OS error; [`PlatformError::Unsupported`] off Windows.
pub fn remove_legacy_run_value() -> Result<(), PlatformError> {
    sys::remove_legacy_run_value()
}

/// Deletes the scheduled task `\Sucrose\Autorun for Sucrose` of the C# app (never its folder); a missing task is success.
/// Only the setup calls this (D-05, Phase 3 D-08).
///
/// # Errors
/// An OS error; [`PlatformError::Unsupported`] off Windows.
pub fn remove_legacy_scheduler_task() -> Result<(), PlatformError> {
    sys::remove_legacy_scheduler_task()
}

/// Whether the C# app's Run value is there: `Ok(false)` when it is not (and off Windows, where the C# app has no entry), an error
/// when the registry cannot tell. "Cannot tell" is never answered as "absent".
///
/// # Errors
/// The registry cannot be read.
pub fn legacy_run_value_exists() -> Result<bool, PlatformError> {
    sys::legacy_run_value_exists()
}

/// Whether the C# app's scheduled task is there, asked of the Task Scheduler with a query: `Ok(false)` when it is not (and off
/// Windows), an error when the query did not start or gave no answer in time. "Cannot tell" is never answered as "absent".
///
/// # Errors
/// The Task Scheduler cannot be asked.
pub fn legacy_scheduler_task_exists() -> Result<bool, PlatformError> {
    sys::legacy_scheduler_task_exists()
}

/// The machine-wide entries of Sucrose (HKLM) that an uninstall has to remove, read without elevation (05-90): which of them exist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MachineEntries {
    /// Sucrose's own token (`App\sucrose.exe`) is in the Winlogon `Userinit` value.
    pub userinit_token: bool,
    /// Sucrose recorded a power override it wrote (`HKLM\Software\Sucrose\PowerOverride`).
    pub power_overrides: bool,
    /// The saved Userinit value exists (`HKLM\Software\Sucrose\UserinitBackup`).
    pub userinit_backup: bool,
    /// The lock screen is installed: the production provider key or `%ProgramFiles%\Sucrose\LockScreen` exists (05-113).
    pub lock_screen: bool,
}

impl MachineEntries {
    /// Whether any entry exists, so the elevated step has something to remove.
    #[must_use]
    pub const fn any(&self) -> bool {
        self.userinit_token || self.power_overrides || self.userinit_backup || self.lock_screen
    }
}

/// Which machine-wide entries of Sucrose exist for the service program `service_exe` (`<root>\App\sucrose.exe`): the token it would
/// have in the Userinit value, the recorded power overrides and the Userinit backup key. Reads only and needs no elevation, so the
/// uninstaller asks for the prompt only when an entry is there.
///
/// # Errors
/// A registry read failed (whether an entry is there is then not known); [`PlatformError::Unsupported`] off Windows.
pub fn machine_entries(service_exe: &Path) -> Result<MachineEntries, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        sys::machine_entries(service_exe)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = service_exe;
        Err(PlatformError::Unsupported("installing"))
    }
}

/// Deletes the file `path` about three seconds from now, after this process has ended (the uninstaller's temporary copy): a
/// hidden `cmd.exe` of the system folder waits and runs one `del` of the one quoted path; no script file is written.
///
/// # Errors
/// A path that is not absolute, is a folder or holds a character the command cannot carry safely; the command did not start;
/// [`PlatformError::Unsupported`] off Windows.
pub fn delete_after_exit(path: &Path) -> Result<(), PlatformError> {
    sys::delete_after_exit(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> UninstallValues {
        UninstallValues {
            display_version: "26.12.15.0".to_owned(),
            setup_path: PathBuf::from(r"C:\Apps\Sucrose\Setup\sucrose-setup.exe"),
            install_location: PathBuf::from(r"C:\Apps\Sucrose"),
            display_icon: PathBuf::from(r"C:\Apps\Sucrose\sucrose.exe"),
            estimated_size_kb: 123_456,
        }
    }

    fn text(entries: &[(&'static str, UninstallValue)], name: &str) -> Option<String> {
        entries
            .iter()
            .find(|(known, _)| *known == name)
            .and_then(|(_, value)| match value {
                UninstallValue::Text(text) => Some(text.clone()),
                UninstallValue::Dword(_) => None,
            })
    }

    #[test]
    fn is_under_compares_case_insensitively_on_whole_folder_names() {
        assert!(is_under(r"c:/a/sucrose/App/x.exe", r"C:\A\Sucrose"));
        assert!(is_under(r"C:\A\SUCROSE\x.exe", r"C:\A\Sucrose\"));
        assert!(is_under(r"\\?\C:\A\Sucrose\x.exe", r"C:\A\Sucrose"));
        assert!(
            !is_under(r"C:\A\Sucrose", r"C:\A\Sucro"),
            "a part of a folder name is no folder"
        );
        assert!(!is_under(r"C:\A\Sucrose2\x.exe", r"C:\A\Sucrose"));
        assert!(
            !is_under(r"C:\A\Sucrose", r"C:\A\Sucrose"),
            "the folder itself is not inside itself"
        );
        assert!(!is_under(r"C:\A\Sucrose\..\Other\x.exe", r"C:\A\Sucrose"));
        assert!(!is_under(r"C:\A\Sucrose\x.exe", ""), "an empty prefix chooses nothing");
        assert!(!is_under(r"C:\A\Sucrose\x.exe", r"C:\"), "a drive root chooses nothing");
        assert!(
            !is_under(r"C:\A\Sucrose\x.exe", r"C:"),
            "a drive letter chooses nothing"
        );
    }

    #[test]
    fn gpu_values_are_chosen_by_whole_folder_prefix() {
        let root = r"C:\Users\Someone\AppData\Local\Sucrose";
        let names = [
            r"C:\Users\Someone\AppData\Local\Sucrose\Sucrose.Launcher\Sucrose.Launcher.exe",
            r"C:\Users\Someone\AppData\Local\Sucrose\App\sucrose.exe",
            r"C:\Users\Someone\AppData\Local\Sucrose2\x.exe",
            r"C:\Users\Someone\AppData\Local\SucroseDev\target\debug\sucrose.exe",
            r"C:\Other\Sucrose\x.exe",
            r"C:\Users\Someone\AppData\Local\Sucrose",
        ];

        let chosen: Vec<&str> = names.iter().copied().filter(|name| is_under(name, root)).collect();

        assert_eq!(chosen, names[..2].to_vec());
    }

    #[test]
    fn the_uninstall_values_are_the_legacy_names_and_types() {
        let entries = values().entries();

        let mut names: Vec<&str> = entries.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        let mut legacy = vec![
            "BundleVersion",
            "Comments",
            "Contact",
            "DisplayIcon",
            "DisplayName",
            "DisplayVersion",
            "EstimatedSize",
            "InstallLocation",
            "NoModify",
            "NoRepair",
            "Publisher",
            "PublisherName",
            "QuietUninstallString",
            "URLInfoAbout",
            "URLUpdateInfo",
            "UninstallString",
        ];
        legacy.sort_unstable();
        assert_eq!(names, legacy);
        let dword = |name: &str| {
            entries
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(dword("NoModify"), Some(UninstallValue::Dword(1)));
        assert_eq!(dword("NoRepair"), Some(UninstallValue::Dword(1)));
        assert_eq!(dword("EstimatedSize"), Some(UninstallValue::Dword(123_456)));
        assert_eq!(
            text(&entries, "UninstallString").as_deref(),
            Some(r#""C:\Apps\Sucrose\Setup\sucrose-setup.exe" --uninstall"#)
        );
        assert_eq!(
            text(&entries, "QuietUninstallString").as_deref(),
            Some(r#""C:\Apps\Sucrose\Setup\sucrose-setup.exe" --uninstall -s"#)
        );
        for name in ["UninstallString", "QuietUninstallString"] {
            let value = text(&entries, name).unwrap_or_default();
            assert!(
                value.contains(" --uninstall"),
                "{name} names the uninstall mode: {value}"
            );
            assert!(
                !value.ends_with("exe\" -s"),
                "{name} is never the silent install flag alone: {value}"
            );
        }
        assert_eq!(text(&entries, "Publisher").as_deref(), Some("Taiizor"));
        assert_eq!(text(&entries, "PublisherName").as_deref(), Some("Taiizor"));
        assert_eq!(
            text(&entries, "DisplayName").as_deref(),
            Some("Sucrose Wallpaper Engine")
        );
        assert_eq!(text(&entries, "DisplayVersion").as_deref(), Some("26.12.15.0"));
        assert_eq!(text(&entries, "BundleVersion").as_deref(), Some("26.12.15.0"));
        assert_eq!(text(&entries, "InstallLocation").as_deref(), Some(r"C:\Apps\Sucrose"));
        assert_eq!(
            text(&entries, "DisplayIcon").as_deref(),
            Some(r"C:\Apps\Sucrose\sucrose.exe")
        );
        assert_eq!(text(&entries, "Contact").as_deref(), Some("taiizor@vegalya.com"));
        assert_eq!(
            text(&entries, "URLInfoAbout").as_deref(),
            Some("https://github.com/Taiizor/Sucrose")
        );
        assert_eq!(
            text(&entries, "URLUpdateInfo").as_deref(),
            Some("https://github.com/Taiizor/Sucrose")
        );
    }

    #[test]
    fn machine_entries_any_is_true_for_each_one_alone() {
        assert!(!MachineEntries::default().any());
        for entries in [
            MachineEntries {
                userinit_token: true,
                ..MachineEntries::default()
            },
            MachineEntries {
                power_overrides: true,
                ..MachineEntries::default()
            },
            MachineEntries {
                userinit_backup: true,
                ..MachineEntries::default()
            },
            MachineEntries {
                lock_screen: true,
                ..MachineEntries::default()
            },
        ] {
            assert!(entries.any(), "{entries:?}");
        }
    }

    #[test]
    fn a_lock_screen_alone_makes_the_uninstaller_ask() {
        let only_the_lock_screen = MachineEntries {
            lock_screen: true,
            ..MachineEntries::default()
        };
        assert!(only_the_lock_screen.any(), "the one prompt is needed to remove it");
        assert!(!only_the_lock_screen.userinit_token && !only_the_lock_screen.power_overrides);
        assert!(!only_the_lock_screen.userinit_backup);
        assert!(
            !MachineEntries::default().lock_screen,
            "nothing installed, nothing to ask for"
        );
    }

    #[test]
    fn only_the_sucrose_uninstall_key_can_be_named() {
        assert_eq!(
            UNINSTALL_SUBKEY,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose"
        );
        let parent = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\";
        let leaf = UNINSTALL_SUBKEY.strip_prefix(parent).unwrap_or_default();
        assert_eq!(
            leaf, "Sucrose",
            "exactly one leaf below Uninstall, and it is Sucrose's own"
        );
        assert!(SHORTCUT_NAME.ends_with(".lnk"));
        // The public calls take no key name: the only registry argument anywhere in this module is the constant.
        assert!(is_shortcut_path(Path::new(SHORTCUT_NAME)));
        assert!(!is_shortcut_path(Path::new("notes.txt")));
        assert!(matches!(
            remove_shortcut(Path::new(r"C:\Windows\System32\cmd.exe")),
            Err(PlatformError::Failed { .. })
        ));
    }

    #[test]
    fn the_legacy_entries_are_the_csharp_names() {
        use crate::autostart::{LEGACY_RUN_VALUE, LEGACY_SCHEDULER_TASK, RUN_VALUE_NAME, SCHEDULER_TASK};

        assert_eq!(LEGACY_RUN_VALUE, "Sucrose");
        assert_eq!(LEGACY_SCHEDULER_TASK, r"\Sucrose\Autorun for Sucrose");
        assert_ne!(LEGACY_RUN_VALUE, RUN_VALUE_NAME, "Sucrose's own value is another one");
        assert_ne!(
            LEGACY_SCHEDULER_TASK, SCHEDULER_TASK,
            "Sucrose's own task is another one"
        );
    }
}
