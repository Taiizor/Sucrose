//! The names of the running processes, for the Remote and Virtual rules (PERF-09, D-23, D-36). The service holds a
//! [`ProcessWatch`] only while one of those rules is armed (D-008) and reads it every 2 s.
//!
//! D-36 outcome: a non-elevated session may not subscribe to `Win32_ProcessStartTrace` (access denied, 0x80041003, on
//! the maintainer's medium-integrity session), so the names come from a ToolHelp snapshot of the processes. Only the
//! caller's match against the legacy lists leaves this module's result: the names themselves are never logged here.

use crate::SysInfoError;

/// The source of the running process names.
#[derive(Debug)]
pub struct ProcessWatch {
    _private: (),
}

impl ProcessWatch {
    /// Opens the source. Fails where the OS has no process list to read.
    pub fn start() -> Result<Self, SysInfoError> {
        #[cfg(windows)]
        {
            snapshot::names().map(|_| Self { _private: () })
        }
        #[cfg(not(windows))]
        {
            Err(SysInfoError::Unsupported("the process list"))
        }
    }

    /// The file names of the processes running now, as Windows reports them (UTF-16 converted), in no particular order.
    pub fn names(&mut self) -> Result<Vec<String>, SysInfoError> {
        #[cfg(windows)]
        {
            snapshot::names()
        }
        #[cfg(not(windows))]
        {
            Err(SysInfoError::Unsupported("the process list"))
        }
    }
}

#[cfg(windows)]
mod snapshot {
    use std::mem::size_of;

    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
        },
    };

    use crate::SysInfoError;

    /// Closes the snapshot handle on every way out.
    struct Snapshot(HANDLE);

    impl Drop for Snapshot {
        fn drop(&mut self) {
            // SAFETY: the handle was returned by CreateToolhelp32Snapshot and is closed once, here; a failure only leaks it.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// The file name of an entry: the UTF-16 text up to the first NUL.
    fn file_name(entry: &PROCESSENTRY32W) -> String {
        let end = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        String::from_utf16_lossy(&entry.szExeFile[..end])
    }

    /// The file names of all processes in one snapshot.
    pub(super) fn names() -> Result<Vec<String>, SysInfoError> {
        // SAFETY: no pointer is passed; the returned handle is owned by `Snapshot`, which closes it.
        let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(|error| SysInfoError::Os {
            call: "taking a snapshot of the processes",
            message: error.to_string(),
        })?;
        let snapshot = Snapshot(handle);
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0),
            ..PROCESSENTRY32W::default()
        };
        let mut names = Vec::new();
        // SAFETY: `snapshot` holds the live snapshot handle and `entry` is a writable PROCESSENTRY32W whose `dwSize` is its
        // size, as both functions require; they keep no pointer.
        let mut more = unsafe { Process32FirstW(snapshot.0, &raw mut entry) }.is_ok();
        while more {
            names.push(file_name(&entry));
            // SAFETY: as for Process32FirstW above.
            more = unsafe { Process32NextW(snapshot.0, &raw mut entry) }.is_ok();
        }
        Ok(names)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::{
        path::PathBuf,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    use super::ProcessWatch;

    const TEST_NAME: &str = "sucrose-watch-test.exe";

    fn listed(watch: &mut ProcessWatch) -> bool {
        watch
            .names()
            .is_ok_and(|names| names.iter().any(|name| name.eq_ignore_ascii_case(TEST_NAME)))
    }

    fn wait_until(watch: &mut ProcessWatch, wanted: bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            if listed(watch) == wanted {
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }

    #[test]
    fn process_watch_lists_a_running_process_and_not_after_it_ends() {
        // A copy of PING.EXE under the target folder (beside the test binary), so the name is ours and cannot be mistaken
        // for a program of the machine.
        let folder: PathBuf = std::env::current_exe()
            .expect("the test binary has a path")
            .parent()
            .expect("the test binary is in a folder")
            .join(format!("process-watch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("the scratch folder under target can be made");
        let copy = folder.join(TEST_NAME);
        let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        std::fs::copy(system.join("System32").join("PING.EXE"), &copy).expect("PING.EXE can be copied");

        let mut watch = ProcessWatch::start().expect("the process list can be read");
        assert!(!listed(&mut watch), "the test process is not running yet");
        let mut child = Command::new(&copy)
            .args(["-n", "20", "127.0.0.1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the copy of PING.EXE starts");
        let appeared = wait_until(&mut watch, true);
        let _ = child.kill();
        let _ = child.wait();
        let gone = wait_until(&mut watch, false);
        let _ = std::fs::remove_dir_all(&folder);
        assert!(appeared, "the running process is listed");
        assert!(gone, "the ended process is not listed");
    }
}
