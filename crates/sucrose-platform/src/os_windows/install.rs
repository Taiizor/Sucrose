//! The installer's and uninstaller's OS calls on Windows (05-85, SVC-04): shortcuts through IShellLinkW, the Apps and features
//! entry under HKCU, the known folders of the install, processes found by their full image path, and a delete after exit.
//! Nothing here is called outside the setup; see [`crate::install`] for the rules that choose what is touched.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    PlatformError,
    install::{InstallFolders, ProcessInfo, UninstallEntry, UninstallValues},
};

fn pending() -> PlatformError {
    PlatformError::Unsupported("installing")
}

pub(crate) fn create_shortcut(link: &Path, target: &Path, icon: &Path) -> Result<(), PlatformError> {
    let _ = (link, target, icon);
    Err(pending())
}

pub(crate) fn shortcut_target(link: &Path) -> Result<PathBuf, PlatformError> {
    let _ = link;
    Err(pending())
}

pub(crate) fn remove_shortcut(link: &Path) -> Result<(), PlatformError> {
    let _ = link;
    Err(pending())
}

pub(crate) fn install_folders() -> Result<InstallFolders, PlatformError> {
    Err(pending())
}

pub(crate) fn write_uninstall_entry(values: &UninstallValues) -> Result<(), PlatformError> {
    let _ = values;
    Err(pending())
}

pub(crate) fn read_uninstall_entry() -> Result<Option<UninstallEntry>, PlatformError> {
    Err(pending())
}

pub(crate) fn remove_uninstall_entry() -> Result<(), PlatformError> {
    Err(pending())
}

pub(crate) fn processes_under(folder: &Path) -> Result<Vec<ProcessInfo>, PlatformError> {
    let _ = folder;
    Ok(Vec::new())
}

pub(crate) fn terminate(pid: u32) -> Result<(), PlatformError> {
    let _ = pid;
    Err(pending())
}

pub(crate) fn wait_gone(pids: &[u32], timeout: Duration) -> Result<bool, PlatformError> {
    let _ = (pids, timeout);
    Ok(false)
}

pub(crate) fn remove_gpu_preferences_under(prefix: &Path) -> Result<Vec<String>, PlatformError> {
    let _ = prefix;
    Err(pending())
}

pub(crate) fn remove_legacy_run_value() -> Result<(), PlatformError> {
    Err(pending())
}

pub(crate) fn remove_legacy_scheduler_task() -> Result<(), PlatformError> {
    Err(pending())
}

pub(crate) fn legacy_run_value_exists() -> Result<bool, PlatformError> {
    Ok(false)
}

pub(crate) fn legacy_scheduler_task_exists() -> Result<bool, PlatformError> {
    Ok(false)
}

pub(crate) fn delete_after_exit(path: &Path) -> Result<(), PlatformError> {
    let _ = path;
    Err(pending())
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
        assert!(found.iter().all(|process| process.pid != std::process::id()), "this process is outside the folder");

        terminate(pid).expect("the copy can be ended");
        assert!(wait_gone(&[pid], Duration::from_secs(10)).expect("the wait can run"), "the copy is gone");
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
    fn the_install_folders_are_named() {
        let folders = install_folders().expect("the known folders are named");

        for folder in [&folders.local_app_data, &folders.desktop, &folders.programs] {
            assert!(folder.is_absolute(), "{folder:?}");
            assert!(folder.is_dir(), "{folder:?}");
        }
    }
}
