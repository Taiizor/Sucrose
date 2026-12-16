//! What a lock found, written to the files the elevated helper made (D-17, T-05-306): the status of the last lock, the
//! strikes of the crash guard and the log.
//!
//! Every write goes through the [`Trust`] check into a file that already exists: the DLL creates no file and no folder
//! here (a missing file stays missing, the helper's Apply makes them), the two JSON files are replaced in place, the log is
//! appended to and stops growing at 1 MiB (legacy section 4.8 deleted its log at 2 MiB; a protected folder is not for the
//! DLL to clean). The log lines hold the Windows build, the result and the end of the session, never a path, a name or
//! anything of the medium.

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sucrose_core::lock_screen::{
    CONFIG_FILE, CrashGuard, GUARD_FILE, LOG_FILE, LOGS_FOLDER, LockConfig, LockStatus, STATUS_FILE,
};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::core::w;

use crate::driver::RecordSink;
use crate::trust::{Open, Trust};

/// The log stops growing at this size (1 MiB).
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// A log line is cut at this many bytes (legacy section 4.8 cut at 1024 characters).
const MAX_LINE_BYTES: usize = 1024;

/// The longest log entry: the time, the line and the line end.
const LOG_MARGIN: u64 = MAX_LINE_BYTES as u64 + 32;

/// The most a JSON file is read from (a config, a status or a guard is far smaller).
const MAX_READ_BYTES: u64 = 64 * 1024;

/// The records of one DLL folder, written through a trust check.
pub struct FileRecords<'a> {
    trust: &'a dyn Trust,
    folder: PathBuf,
    trusted: bool,
}

impl<'a> FileRecords<'a> {
    /// The records in `folder` (the folder of the DLL); nothing is read or written unless `trust` accepts the folder.
    #[must_use]
    pub fn new(trust: &'a dyn Trust, folder: PathBuf) -> Self {
        let trusted = trust.folder_is_trusted(&folder);
        Self { trust, folder, trusted }
    }

    fn read_text(&self, path: &Path) -> Option<String> {
        if !self.trusted {
            return None;
        }
        let file = self.trust.open_existing(path, Open::Read)?;
        let mut text = String::new();
        file.take(MAX_READ_BYTES).read_to_string(&mut text).ok()?;
        Some(text)
    }

    fn replace_text(&self, path: &Path, text: &str) {
        if !self.trusted {
            return;
        }
        let Some(mut file) = self.trust.open_existing(path, Open::Replace) else {
            return;
        };
        // The right file is open: only now is it emptied, and written from its start.
        let written = file
            .set_len(0)
            .and_then(|()| file.rewind())
            .and_then(|()| file.write_all(text.as_bytes()));
        drop(written);
    }

    /// The config the helper wrote; `None` (with one log line) when it is missing, untrusted, unreadable, newer than this
    /// build reads or not a config.
    pub fn read_config(&mut self) -> Option<LockConfig> {
        let Some(text) = self.read_text(&self.folder.join(CONFIG_FILE)) else {
            self.log("hook: inert, no readable config");
            return None;
        };
        match LockConfig::parse(&text) {
            Ok(config) => Some(config),
            Err(error) => {
                self.log(&format!("hook: inert, the config is refused ({error})"));
                None
            }
        }
    }
}

impl RecordSink for FileRecords<'_> {
    fn status(&mut self) -> Option<LockStatus> {
        serde_json::from_str(&self.read_text(&self.folder.join(STATUS_FILE))?).ok()
    }

    fn guard_strikes(&mut self) -> Option<u8> {
        let guard: CrashGuard = serde_json::from_str(&self.read_text(&self.folder.join(GUARD_FILE))?).ok()?;
        Some(guard.strikes)
    }

    fn write_status(&mut self, status: &LockStatus) {
        if let Ok(text) = serde_json::to_string_pretty(status) {
            self.replace_text(&self.folder.join(STATUS_FILE), &text);
        }
    }

    fn write_guard(&mut self, strikes: u8) {
        if let Ok(text) = serde_json::to_string_pretty(&CrashGuard { strikes }) {
            self.replace_text(&self.folder.join(GUARD_FILE), &text);
        }
    }

    fn log(&mut self, line: &str) {
        if !self.trusted {
            return;
        }
        let path = self.folder.join(LOGS_FOLDER).join(LOG_FILE);
        let Some(mut file) = self.trust.open_existing(&path, Open::Append) else {
            return;
        };
        let line = &line[..line.floor_char_boundary(MAX_LINE_BYTES)];
        let text = format!("{} {line}\r\n", time_of_day());
        let size = file.metadata().map_or(u64::MAX, |meta| meta.len());
        // Hard stop: once the room that is left could not hold the longest line, nothing more is written, however short.
        if size.saturating_add(LOG_MARGIN) > MAX_LOG_BYTES {
            return;
        }
        drop(file.write_all(text.as_bytes()));
    }
}

/// `HH:MM:SS.mmm` (UTC) of now.
fn time_of_day() -> String {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since.as_secs() % 86_400;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        since.subsec_millis()
    )
}

/// The Windows build number and the update build revision (UBR), both read only; 0 where the system does not say.
#[must_use]
pub fn windows_build() -> (u32, u32) {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..OSVERSIONINFOW::default()
    };
    // SAFETY: `info` is a valid OSVERSIONINFOW with its size set; RtlGetVersion only fills it.
    let build = if unsafe { RtlGetVersion(&mut info) }.is_ok() {
        info.dwBuildNumber
    } else {
        0
    };
    let mut ubr = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the key and value names are constant wide strings; `ubr` is a valid out buffer of `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("UBR"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut ubr).cast()),
            Some(&mut size),
        )
    };
    (build, if status == ERROR_SUCCESS { ubr } else { 0 })
}

#[cfg(test)]
mod tests {
    use sucrose_core::lock_screen::{DecoderKind, Elements, EndKind};

    use super::*;
    use crate::trust::TestOwnFolder;

    /// A per-process scratch folder under `target/` that is removed when it goes out of scope.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/lockscreen-scratch")
                .join(format!("{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join(LOGS_FOLDER)).expect("a scratch folder");
            Self(root)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_log_stops_at_one_mebibyte_and_never_creates_a_file() {
        let scratch = Scratch::new("records-log");
        let trust = TestOwnFolder::new(scratch.0.clone());
        let log_path = scratch.0.join(LOGS_FOLDER).join(LOG_FILE);
        let mut records = FileRecords::new(&trust, scratch.0.clone());

        // No log file yet: the DLL creates none, and no folder either.
        std::fs::remove_dir_all(scratch.0.join(LOGS_FOLDER)).expect("the scratch Logs folder");
        records.log("hook: worker started");
        records.write_guard(1);
        records.write_status(&LockStatus::default());
        assert!(!log_path.exists(), "the log is not created");
        assert!(!scratch.0.join(LOGS_FOLDER).exists(), "the folder is not created");
        assert!(!scratch.0.join(GUARD_FILE).exists(), "the guard file is not created");
        assert!(!scratch.0.join(STATUS_FILE).exists(), "the status file is not created");

        // With the file made (by the helper), lines are appended with a time, and the size stops at 1 MiB.
        std::fs::create_dir_all(scratch.0.join(LOGS_FOLDER)).expect("the Logs folder");
        std::fs::write(&log_path, "").expect("the log file");
        records.log("hook: worker started");
        let first = std::fs::read_to_string(&log_path).expect("the log");
        assert!(first.ends_with(" hook: worker started\r\n"), "{first:?}");
        assert_eq!(
            first.as_bytes()[2],
            b':',
            "a HH:MM:SS.mmm time starts the line: {first:?}"
        );
        let line = "x".repeat(1000);
        for _ in 0..1500 {
            records.log(&line);
        }
        let size = std::fs::metadata(&log_path).expect("the log").len();
        assert!(size <= MAX_LOG_BYTES, "the log is {size} bytes");
        assert!(size > MAX_LOG_BYTES - 2 * LOG_MARGIN, "it filled up to the cap: {size}");
        records.log("hook: one more");
        assert_eq!(
            std::fs::metadata(&log_path).expect("the log").len(),
            size,
            "it stopped growing"
        );
    }

    #[test]
    fn status_guard_and_config_are_read_and_replaced_in_place_and_an_untrusted_folder_is_left_alone() {
        let scratch = Scratch::new("records-json");
        let trust = TestOwnFolder::new(scratch.0.clone());
        let status_path = scratch.0.join(STATUS_FILE);
        let guard_path = scratch.0.join(GUARD_FILE);
        std::fs::write(&status_path, "x".repeat(500)).expect("a long old status");
        std::fs::write(&guard_path, "{}").expect("an empty guard");
        std::fs::write(
            scratch.0.join(CONFIG_FILE),
            r#"{"version":1,"enabled":true,"kind":"gif","medium":"Medium.gif","fit":"fit","muted":true}"#,
        )
        .expect("a config");
        let mut records = FileRecords::new(&trust, scratch.0.clone());

        assert_eq!(records.status(), None, "a file that is not JSON reads as no status");
        assert_eq!(records.guard_strikes(), Some(0));
        let status = LockStatus {
            build: 26100,
            ubr: 1000,
            elements: Some(Elements::Found),
            decoder: Some(DecoderKind::Gif),
            end: Some(EndKind::Quiet),
        };
        records.write_status(&status);
        records.write_guard(2);
        assert_eq!(
            records.status(),
            Some(status),
            "the shorter text replaced the longer one completely"
        );
        assert_eq!(records.guard_strikes(), Some(2));
        let config = records.read_config().expect("the config");
        assert!(config.enabled && config.medium.as_deref() == Some("Medium.gif"));

        // A folder the trust check refuses is neither read nor written.
        let other = TestOwnFolder::new(scratch.0.join("elsewhere"));
        let mut refused = FileRecords::new(&other, scratch.0.clone());
        assert_eq!(refused.status(), None);
        assert!(refused.read_config().is_none());
        refused.write_guard(0);
        assert_eq!(records.guard_strikes(), Some(2));
    }

    #[test]
    fn the_windows_build_is_read_without_writing_anything() {
        let (build, ubr) = windows_build();
        assert!(build >= 10_240, "a Windows 10 or 11 build number: {build}");
        assert!(ubr < 100_000, "a revision: {ubr}");
    }
}
