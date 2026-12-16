//! The installer's and uninstaller's OS calls on Windows (05-85, SVC-04): shortcuts through IShellLinkW, the Apps and features
//! entry under HKCU, the known folders of the install, processes found by their full image path, and a delete after exit.
//! Nothing here is called outside the setup; see [`crate::install`] for the rules that choose what is touched. The two
//! start entries of the C# app and the GPU preference values live beside the code that already knows their keys
//! ([`super::autostart`], [`super::scheduler`], [`super::gpu`]); this module only forwards to them.

use std::{
    ffi::OsStr,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, ERROR_SUCCESS, HANDLE, RPC_E_CHANGED_MODE, WAIT_OBJECT_0},
        Storage::FileSystem::WIN32_FIND_DATAW,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
                IPersistFile, STGM_READ,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
            Registry::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, RegDeleteTreeW, RegSetValueExW},
            SystemInformation::GetSystemDirectoryW,
            Threading::{
                CREATE_NO_WINDOW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
                WaitForSingleObject,
            },
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HRESULT, Interface, PCWSTR, PWSTR},
};

use super::{
    autostart::{self, Key, win32_error, write_text},
    os_error,
};
use crate::{
    PlatformError,
    install::{
        DISPLAY_NAME, InstallFolders, ProcessInfo, UNINSTALL_SUBKEY, UninstallEntry, UninstallValue, UninstallValues,
        is_under,
    },
};

/// What the hidden command of [`delete_after_exit`] waits before it deletes: `ping` with four echoes waits about three
/// seconds, works without a console and needs no input (`timeout` refuses a redirected input).
const DELETE_WAIT: &str = "ping -n 4 127.0.0.1 >nul";

/// The text an error of the setup's own checks carries.
fn refused(message: &str) -> PlatformError {
    PlatformError::Failed {
        context: "installing",
        message: message.to_owned(),
    }
}

/// NUL-terminated UTF-16 of `text`.
fn wide_os(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

/// COM on the calling thread for the length of one call. It is the first local of the caller, so every COM object of the call is
/// released before it uninitialises COM; a thread that is another kind of apartment already keeps it.
struct Apartment {
    owned: bool,
}

impl Apartment {
    fn enter() -> Result<Self, PlatformError> {
        // SAFETY: no pointer is passed; a success (S_OK or S_FALSE) is paired with the CoUninitialize in Drop.
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result.is_ok() {
            Ok(Self { owned: true })
        } else if result == RPC_E_CHANGED_MODE {
            Ok(Self { owned: false })
        } else {
            Err(os_error(
                "initialising COM for the shortcut",
                &windows::core::Error::from(result),
            ))
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: pairs the successful CoInitializeEx of `enter` on this thread; the COM objects of the call were dropped
            // before, because the guard is the first local of the caller.
            unsafe { CoUninitialize() };
        }
    }
}

/// Closes a handle when dropped.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful OpenProcess or CreateToolhelp32Snapshot and is closed exactly once, here.
        // A failed close cannot be acted on.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub(crate) fn create_shortcut(link: &Path, target: &Path, icon: &Path) -> Result<(), PlatformError> {
    if !target.is_absolute() || !icon.is_absolute() || !link.is_absolute() {
        return Err(refused("a shortcut path is not absolute"));
    }
    let _apartment = Apartment::enter()?;
    // SAFETY: COM is initialised on this thread; ShellLink is the documented class of IShellLinkW.
    let shell: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| os_error("creating the shortcut", &error))?;
    let target_text = wide_os(target.as_os_str());
    let icon_text = wide_os(icon.as_os_str());
    let folder_text = wide_os(target.parent().unwrap_or(target).as_os_str());
    let description = wide_os(OsStr::new(DISPLAY_NAME));
    // SAFETY: `shell` is a live interface and every string is NUL-terminated and outlives its call.
    unsafe {
        shell
            .SetPath(PCWSTR(target_text.as_ptr()))
            .and_then(|()| shell.SetIconLocation(PCWSTR(icon_text.as_ptr()), 0))
            .and_then(|()| shell.SetWorkingDirectory(PCWSTR(folder_text.as_ptr())))
            .and_then(|()| shell.SetDescription(PCWSTR(description.as_ptr())))
    }
    .map_err(|error| os_error("filling the shortcut", &error))?;
    let file: IPersistFile = shell.cast().map_err(|error| os_error("saving the shortcut", &error))?;
    let link_text = wide_os(link.as_os_str());
    // SAFETY: `file` is a live interface and the path is NUL-terminated and outlives the call.
    unsafe { file.Save(PCWSTR(link_text.as_ptr()), true) }.map_err(|error| os_error("saving the shortcut", &error))
}

pub(crate) fn shortcut_target(link: &Path) -> Result<PathBuf, PlatformError> {
    let _apartment = Apartment::enter()?;
    // SAFETY: COM is initialised on this thread; ShellLink is the documented class of IShellLinkW.
    let shell: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| os_error("creating the shortcut", &error))?;
    let file: IPersistFile = shell.cast().map_err(|error| os_error("reading the shortcut", &error))?;
    let link_text = wide_os(link.as_os_str());
    // SAFETY: `file` is a live interface and the path is NUL-terminated and outlives the call.
    unsafe { file.Load(PCWSTR(link_text.as_ptr()), STGM_READ) }
        .map_err(|error| os_error("reading the shortcut", &error))?;
    let mut buffer = [0_u16; 1024];
    let mut found = WIN32_FIND_DATAW::default();
    // SAFETY: `shell` is a live interface; the buffer is writable for its whole length and `found` is a valid out pointer;
    // flag 0 asks for the long path.
    unsafe { shell.GetPath(&mut buffer, &raw mut found, 0) }
        .map_err(|error| os_error("reading the shortcut", &error))?;
    let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

pub(crate) fn remove_shortcut(link: &Path) -> Result<(), PlatformError> {
    match std::fs::remove_file(link) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(PlatformError::Failed {
            context: "removing the shortcut",
            message: error.to_string(),
        }),
    }
}

pub(crate) fn install_folders() -> Result<InstallFolders, PlatformError> {
    super::known_folders::install_folders()
}

/// Writes the DWORD value `name` of `key`.
fn write_dword(key: &Key, name: &str, value: u32) -> Result<(), PlatformError> {
    let name = autostart::wide(name);
    // SAFETY: `name` is NUL-terminated and outlives the call; the data is the four bytes REG_DWORD expects.
    let status = unsafe {
        RegSetValueExW(
            key.0,
            PCWSTR(name.as_ptr()),
            None,
            REG_DWORD,
            Some(&value.to_le_bytes()),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(win32_error("RegSetValueExW", status));
    }
    Ok(())
}

pub(crate) fn write_uninstall_entry(values: &UninstallValues) -> Result<(), PlatformError> {
    let key = autostart::open_or_create(UNINSTALL_SUBKEY)?;
    for (name, value) in values.entries() {
        match value {
            UninstallValue::Text(text) => write_text(&key, name, &text)?,
            UninstallValue::Dword(number) => write_dword(&key, name, number)?,
        }
    }
    Ok(())
}

pub(crate) fn read_uninstall_entry() -> Result<Option<UninstallEntry>, PlatformError> {
    let Some(key) = autostart::open(UNINSTALL_SUBKEY, KEY_QUERY_VALUE)? else {
        return Ok(None);
    };
    Ok(Some(UninstallEntry {
        display_version: autostart::read_text(&key, "DisplayVersion")?,
        install_location: autostart::read_text(&key, "InstallLocation")?,
        uninstall_string: autostart::read_text(&key, "UninstallString")?,
        display_icon: autostart::read_text(&key, "DisplayIcon")?,
    }))
}

pub(crate) fn remove_uninstall_entry() -> Result<(), PlatformError> {
    let subkey = autostart::wide(UNINSTALL_SUBKEY);
    // SAFETY: `subkey` is the NUL-terminated constant key of Sucrose's own entry and outlives the call.
    let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr())) };
    if status != ERROR_SUCCESS && !autostart::is_missing(status) {
        return Err(win32_error("RegDeleteTreeW", status));
    }
    Ok(())
}

/// The full image path of the process `pid`, or `None` when the OS does not let this process read it.
fn image_path(pid: u32, buffer: &mut [u16]) -> Option<PathBuf> {
    // SAFETY: only the query right is asked for; the result is checked and the handle is closed by the guard.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let process = Handle(process);
    let mut length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
    // SAFETY: `process` is an open handle with the query right; `buffer` holds `length` writable UTF-16 units and `length` is a
    // valid in-out pointer.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &raw mut length,
        )
    }
    .ok()?;
    let text = buffer.get(..length as usize)?;
    Some(PathBuf::from(String::from_utf16_lossy(text)))
}

pub(crate) fn processes_under(folder: &Path) -> Result<Vec<ProcessInfo>, PlatformError> {
    if !folder.is_absolute() {
        return Err(refused("the folder to look in is not absolute"));
    }
    let folder_text = folder.to_string_lossy();
    // SAFETY: no pointer is passed; the snapshot handle is closed by the guard.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|error| os_error("listing the processes", &error))?;
    let snapshot = Handle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..PROCESSENTRY32W::default()
    };
    let mut buffer = vec![0_u16; 32_768];
    let own = std::process::id();
    let mut found = Vec::new();
    // SAFETY: `snapshot` is an open snapshot handle and `entry` is a valid entry whose size is set.
    let mut more = unsafe { Process32FirstW(snapshot.0, &raw mut entry) }.is_ok();
    while more {
        let pid = entry.th32ProcessID;
        if pid != own
            && let Some(image) = image_path(pid, &mut buffer)
            && is_under(&image.to_string_lossy(), &folder_text)
        {
            found.push(ProcessInfo { pid, image });
        }
        // SAFETY: as for Process32FirstW above.
        more = unsafe { Process32NextW(snapshot.0, &raw mut entry) }.is_ok();
    }
    Ok(found)
}

pub(crate) fn terminate(pid: u32) -> Result<(), PlatformError> {
    // Decided before any OS call: the setup never ends itself.
    if pid == std::process::id() {
        return Err(refused("the setup does not end itself"));
    }
    // SAFETY: only the terminate right is asked for; the result is checked and the handle is closed by the guard.
    let process = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }
        .map_err(|error| os_error("opening the process to end", &error))?;
    let process = Handle(process);
    // SAFETY: `process` is an open handle with the terminate right.
    unsafe { TerminateProcess(process.0, 1) }.map_err(|error| os_error("ending the process", &error))
}

/// Whether the process `pid` has ended: it cannot be opened because it does not exist, or its handle is signalled.
fn is_gone(pid: u32) -> bool {
    // SAFETY: only the synchronize right is asked for; the result is checked and the handle is closed by the guard.
    match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        Ok(process) => {
            let process = Handle(process);
            // SAFETY: `process` is an open handle with the synchronize right; a zero wait only polls it.
            unsafe { WaitForSingleObject(process.0, 0) == WAIT_OBJECT_0 }
        }
        // Any other failure (access denied) means the process may still run.
        Err(error) => error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0),
    }
}

pub(crate) fn wait_gone(pids: &[u32], timeout: Duration) -> Result<bool, PlatformError> {
    let started = Instant::now();
    loop {
        if pids.iter().all(|pid| is_gone(*pid)) {
            return Ok(true);
        }
        if started.elapsed() >= timeout {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(crate) fn remove_gpu_preferences_under(prefix: &Path) -> Result<Vec<String>, PlatformError> {
    if !prefix.is_absolute() {
        return Err(refused("the folder of the GPU preferences is not absolute"));
    }
    super::gpu::remove_preferences_under(&prefix.to_string_lossy())
}

/// Which machine-wide entries of Sucrose exist, read without elevation (HKLM is readable by every user): the token of
/// `service_exe` in the Userinit value, a recorded power override, the Userinit backup key and the lock screen (05-113).
pub(crate) fn machine_entries(service_exe: &Path) -> Result<crate::install::MachineEntries, PlatformError> {
    use crate::power_override::{OVERRIDE_PROCESSES, OverrideStore as _};
    use windows::Win32::System::Registry::KEY_QUERY_VALUE as QUERY;

    let userinit_token = super::userinit::userinit_exists(service_exe)?;
    let userinit_backup = super::userinit::open(super::userinit::BACKUP_KEY, QUERY)
        .map_err(|error| PlatformError::Failed {
            context: "installing",
            message: error.to_string(),
        })?
        .is_some();
    let recorded = super::power_override::WindowsOverrides
        .recorded()
        .map_err(|error| PlatformError::Failed {
            context: "installing",
            message: error.to_string(),
        })?;
    let power_overrides = recorded
        .iter()
        .any(|name| OVERRIDE_PROCESSES.iter().any(|known| known.eq_ignore_ascii_case(name)));
    Ok(crate::install::MachineEntries {
        userinit_token,
        power_overrides,
        userinit_backup,
        lock_screen: super::lock_screen::lock_screen_installed(),
    })
}

pub(crate) fn remove_legacy_run_value() -> Result<(), PlatformError> {
    autostart::remove_legacy_run_value()
}

pub(crate) fn remove_legacy_scheduler_task() -> Result<(), PlatformError> {
    super::scheduler::delete_legacy_task()
}

pub(crate) fn legacy_run_value_exists() -> Result<bool, PlatformError> {
    autostart::legacy_run_value_exists()
}

pub(crate) fn legacy_scheduler_task_exists() -> Result<bool, PlatformError> {
    autostart::legacy_task_exists()
}

/// The arguments of the hidden command that deletes `path` after a wait: `/d /s /c` and one command line whose only path is
/// quoted. A path that is not absolute or holds a character that could end the quote, expand a variable or choose several
/// files is refused.
fn delete_arguments(path: &Path) -> Result<String, PlatformError> {
    let text = path.to_string_lossy();
    if !path.is_absolute() {
        return Err(refused("the file to delete is not absolute"));
    }
    if text
        .chars()
        .any(|c| c.is_control() || matches!(c, '"' | '%' | '*' | '?'))
    {
        return Err(refused("the file to delete has a character the command cannot carry"));
    }
    Ok(format!(r#"/d /s /c "{DELETE_WAIT} & del /f /q "{text}"""#))
}

pub(crate) fn delete_after_exit(path: &Path) -> Result<(), PlatformError> {
    let arguments = delete_arguments(path)?;
    // `del` of a folder deletes every file inside it.
    if path.is_dir() {
        return Err(refused("the path to delete is a folder"));
    }
    let mut buffer = [0_u16; 260];
    // SAFETY: the buffer is writable for its whole length.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(refused("the system folder cannot be read"));
    }
    let cmd = PathBuf::from(String::from_utf16_lossy(&buffer[..length])).join("cmd.exe");
    // The command has to outlive this process (it waits for it to end), so it is never waited for.
    #[allow(clippy::zombie_processes)]
    Command::new(cmd)
        .raw_arg(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map(drop)
        .map_err(|error| PlatformError::Failed {
            context: "deleting after exit",
            message: error.to_string(),
        })
}

#[cfg(test)]
mod tests {
    use std::{
        os::windows::process::CommandExt,
        path::{Path, PathBuf},
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };

    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    use super::*;

    /// A scratch folder under the workspace's target folder, named after this process and removed when it drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(Path::parent)
                .expect("the crate sits two folders below the workspace root");
            let dir = root.join("target").join(format!("{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("the scratch folder can be made under target");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Ends the one child it holds when the test ends, however it ends.
    struct ChildGuard(Child);

    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn system_cmd() -> PathBuf {
        std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
            .join("System32")
            .join("cmd.exe")
    }

    #[test]
    fn a_process_started_from_a_folder_is_found_and_ended() {
        let scratch = Scratch::new("85-proc");
        let copy = scratch.0.join("sucrose-test-process.exe");
        std::fs::copy(system_cmd(), &copy).expect("cmd.exe can be copied under target");
        // No window and no focus: the copy waits on a stdin pipe this test keeps open, so it starts no child process.
        let child = Command::new(&copy)
            .args(["/d", "/q", "/k"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .expect("the copy starts");
        let pid = child.id();
        let _guard = ChildGuard(child);

        let found = processes_under(&scratch.0).expect("the process list can be read");
        assert_eq!(found.iter().map(|process| process.pid).collect::<Vec<_>>(), vec![pid]);
        assert!(
            found.iter().all(|process| process.pid != std::process::id()),
            "this process is outside the folder"
        );

        terminate(pid).expect("the copy can be ended");
        assert!(
            wait_gone(&[pid], Duration::from_secs(10)).expect("the wait can run"),
            "the copy is gone"
        );
    }

    #[test]
    fn the_delete_command_names_one_quoted_path() {
        let arguments = delete_arguments(Path::new(r"C:\Temp\a b\Sucrose-Setup.exe")).expect("a plain path");
        assert_eq!(
            arguments,
            r#"/d /s /c "ping -n 4 127.0.0.1 >nul & del /f /q "C:\Temp\a b\Sucrose-Setup.exe"""#
        );
        for refused in [
            r#"C:\Temp\a"b.exe"#,
            r"C:\Temp\%PATH%.exe",
            r"C:\Temp\*.exe",
            r"C:\Temp\a?.exe",
            "relative.exe",
        ] {
            assert!(delete_arguments(Path::new(refused)).is_err(), "{refused}");
        }
    }

    #[test]
    fn terminate_refuses_the_calling_process() {
        assert!(terminate(std::process::id()).is_err());
    }

    #[test]
    fn a_shortcut_is_made_read_and_removed() {
        let scratch = Scratch::new("85-links");
        let target = scratch.0.join("target-file.exe");
        std::fs::write(&target, b"x").expect("the target can be written");
        let link = scratch.0.join(crate::install::SHORTCUT_NAME);

        crate::install::create_shortcut(&link, &target, &target).expect("the shortcut is made");
        assert!(link.is_file());
        let read = shortcut_target(&link).expect("the shortcut is read");
        assert!(
            read.to_string_lossy().eq_ignore_ascii_case(&target.to_string_lossy()),
            "{read:?} is {target:?}"
        );

        remove_shortcut(&link).expect("the shortcut is removed");
        assert!(!link.exists());
        remove_shortcut(&link).expect("a missing shortcut is success");
    }

    #[test]
    fn delete_after_exit_removes_the_file() {
        let scratch = Scratch::new("85-del");
        let file = scratch.0.join("to delete.txt");
        std::fs::write(&file, b"x").expect("the file can be written");

        delete_after_exit(&file).expect("the command starts");

        let started = Instant::now();
        while file.exists() && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!file.exists(), "the file is gone within 10 s");
    }

    #[test]
    fn machine_entries_are_read_without_a_token_for_a_scratch_service() {
        let scratch = Scratch::new("90-machine");
        let service = scratch.0.join("App").join("sucrose.exe");

        let entries =
            crate::install::machine_entries(&service).expect("the machine entries are read (HKLM, read only)");

        assert!(
            !entries.userinit_token,
            "no Userinit value holds a path inside a scratch folder"
        );
    }

    #[test]
    fn the_install_folders_are_named() {
        let folders = install_folders().expect("the known folders are named");

        for folder in [&folders.local_app_data, &folders.desktop, &folders.programs] {
            assert!(folder.is_absolute(), "{folder:?}");
            assert!(folder.is_dir(), "{folder:?}");
        }
    }
}
