//! The log bundle and Clear Logs (SVC-07). The bundle is the legacy Create Log File of the Launcher: one zip holding the `Log` and
//! `Setting` folders of the data folder under those two names, without the `Objectionable.json` settings file, with no path
//! redaction (planner confirmation 6: the System page hint asks the person to look through it before sharing). Clear Logs deletes
//! the log files the running Sucrose processes are not writing; one function, [`clear_plan`], lists them for the size the System page
//! shows and for the deletion, so the two always agree.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use sucrose_platform::LocalStamp;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::i18n::tr;

/// The settings file the bundle leaves out (the legacy `ObjectionableSettingManager` file), matched without regard to letter case.
pub const OBJECTIONABLE_FILE: &str = "Objectionable.json";

/// The name of the log folder in the data folder, and of its place in the bundle.
const LOG_FOLDER: &str = "Log";

/// The name of the settings folder in the data folder, and of its place in the bundle.
const SETTING_FOLDER: &str = "Setting";

/// Why a bundle was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleFailure {
    /// The destination cannot be written: a missing folder, no permission, a full disk, a locked file.
    Access,
    /// The archive could not be built for another reason.
    Other,
}

/// How [`write_bundle`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleOutcome {
    /// The zip is at the destination; `bytes` is its size.
    Written {
        /// The size of the zip.
        bytes: u64,
    },
    /// Nothing is at the destination (a `.tmp` file that was begun is removed).
    Failed(BundleFailure),
}

/// The name of a log bundle made at `stamp`: the legacy `sucrose_log_yyyyMMdd_HHmmss.zip` in local time.
#[must_use]
pub fn default_bundle_name(stamp: LocalStamp) -> String {
    format!(
        "sucrose_log_{:04}{:02}{:02}_{:02}{:02}{:02}.zip",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second
    )
}

/// What the save dialog of Create Log File is asked for: the texts and the file name it starts with. The folder is the Desktop, as
/// the legacy dialog's `InitialDirectory`, which the platform's dialog chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    /// The window title (`Launcher.SaveDialogTitle`).
    pub title: String,
    /// The file type filter in the legacy form `Text|*.ext|Text|*.ext` (`Launcher.SaveDialogFilter`).
    pub filter: String,
    /// The file name the dialog starts with.
    pub default_name: String,
}

/// The request of the Create Log File dialog made at `stamp`.
#[must_use]
pub fn save_request(stamp: LocalStamp) -> SaveRequest {
    SaveRequest {
        title: tr("Launcher.SaveDialogTitle"),
        filter: tr("Launcher.SaveDialogFilter"),
        default_name: default_bundle_name(stamp),
    }
}

/// Asks `picker` (the native save dialog) where to write the bundle: `None` when the person cancels, which does nothing.
pub fn choose_destination(picker: impl FnOnce(&SaveRequest) -> Option<PathBuf>, stamp: LocalStamp) -> Option<PathBuf> {
    picker(&save_request(stamp))
}

/// The path `dest` with `.tmp` appended: where the zip is written before the rename.
fn temporary_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

/// Whether the file `name` stays out of the bundle: the objectionable settings, and a `.tmp` file (a bundle on its way).
fn left_out(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == OBJECTIONABLE_FILE.to_ascii_lowercase() || lower.ends_with(".tmp")
}

/// The files of `dir` and of its folders as (path, name inside the bundle) in name order, folders after the files of their
/// parent. A link is never followed; a folder that cannot be read has no files.
fn collect(dir: &Path, prefix: &str, out: &mut Vec<(PathBuf, String)>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for entry in read.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            folders.push(name);
        } else if kind.is_file() && !left_out(&name) {
            files.push(name);
        }
    }
    files.sort();
    folders.sort();
    for name in files {
        out.push((dir.join(&name), format!("{prefix}{name}")));
    }
    for name in folders {
        collect(&dir.join(&name), &format!("{prefix}{name}/"), out);
    }
}

fn zip_failure(error: zip::result::ZipError) -> BundleFailure {
    match error {
        zip::result::ZipError::Io(_) => BundleFailure::Access,
        _ => BundleFailure::Other,
    }
}

/// Writes the zip at `tmp`: every file as far as it is when it is opened, so a log file the logger keeps writing is copied up to
/// the length it had then.
fn build(data_dir: &Path, tmp: &Path) -> Result<(), BundleFailure> {
    let mut entries = Vec::new();
    collect(&data_dir.join(LOG_FOLDER), &format!("{LOG_FOLDER}/"), &mut entries);
    collect(
        &data_dir.join(SETTING_FOLDER),
        &format!("{SETTING_FOLDER}/"),
        &mut entries,
    );
    let file = File::create(tmp).map_err(|_| BundleFailure::Access)?;
    let mut writer = ZipWriter::new(file);
    for (path, name) in entries {
        // A file that cannot be opened now (it vanished, or another program holds it exclusively) is left out, not a failure.
        let Ok(mut source) = File::open(&path) else {
            tracing::info!(reason = "cannot open", "log bundle skipped a file");
            continue;
        };
        let length = source.metadata().map_or(0, |meta| meta.len());
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(length >= u64::from(u32::MAX));
        writer.start_file(name, options).map_err(zip_failure)?;
        io::copy(&mut (&mut source).take(length), &mut writer).map_err(|_| BundleFailure::Access)?;
    }
    let file = writer.finish().map_err(zip_failure)?;
    file.sync_all().map_err(|_| BundleFailure::Access)
}

/// Writes the log bundle of the data folder `data_dir` at `dest` through `<dest>.tmp` and a rename, so `dest` never holds half a
/// zip and a failure leaves nothing behind. The `Log` and `Setting` folders go in under those names; an empty or missing `Log` folder
/// gives a bundle of the settings. Logs `log bundle written` or `log bundle failed` and never the path.
#[must_use]
pub fn write_bundle(data_dir: &Path, dest: &Path) -> BundleOutcome {
    let tmp = temporary_path(dest);
    let result = build(data_dir, &tmp).and_then(|()| fs::rename(&tmp, dest).map_err(|_| BundleFailure::Access));
    match result {
        Ok(()) => {
            let bytes = fs::metadata(dest).map_or(0, |meta| meta.len());
            tracing::info!(bytes, "log bundle written");
            BundleOutcome::Written { bytes }
        }
        Err(failure) => {
            let _ = fs::remove_file(&tmp);
            let reason = match failure {
                BundleFailure::Access => "access",
                BundleFailure::Other => "other",
            };
            tracing::warn!(reason, "log bundle failed");
            BundleOutcome::Failed(failure)
        }
    }
}

/// The date of `now` in UTC as `YYYY-MM-DD`: the date in the name of the daily log files (`sucrose-log` rolls in UTC).
#[must_use]
pub fn utc_date(now: SystemTime) -> String {
    let seconds = now.duration_since(UNIX_EPOCH).map_or(0, |after| after.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The names of the log files the running Sucrose processes write now (the `sucrose-log` daily file names): `Service.<today>.log`,
/// `Portal.<today>.log` while a Portal is connected, and `Renderer-<slot>.<today>.log` for each running renderer slot.
#[must_use]
pub fn current_run_files(today: &str, portal_connected: bool, running_slots: &[u8]) -> Vec<String> {
    let mut names = vec![format!("Service.{today}.log")];
    if portal_connected {
        names.push(format!("Portal.{today}.log"));
    }
    let mut slots = running_slots.to_vec();
    slots.sort_unstable();
    slots.dedup();
    names.extend(slots.into_iter().map(|slot| format!("Renderer-{slot}.{today}.log")));
    names
}

/// One file Clear Logs deletes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClearEntry {
    /// The file's path.
    pub path: PathBuf,
    /// Its size in bytes when the plan was made.
    pub bytes: u64,
}

/// What Clear Logs deletes: every regular file of the log folder except the files of the current run, and their total size. The
/// System page shows `bytes` in its question and [`clear_logs`] deletes `files`, so the two agree.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClearPlan {
    /// The files, in name order.
    pub files: Vec<ClearEntry>,
    /// Their total size.
    pub bytes: u64,
}

/// Lists the regular files of `log_dir` except those named in `keep` (without regard to letter case) with their sizes. A link is
/// never followed or listed; a folder that cannot be read gives an empty plan.
#[must_use]
pub fn clear_plan(log_dir: &Path, keep: &[String]) -> ClearPlan {
    let Ok(read) = fs::read_dir(log_dir) else {
        return ClearPlan::default();
    };
    let mut files = Vec::new();
    for entry in read.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if keep.iter().any(|kept| kept.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        files.push(ClearEntry {
            path: entry.path(),
            bytes: meta.len(),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let bytes = files.iter().map(|file| file.bytes).sum();
    ClearPlan { files, bytes }
}

/// What [`clear_logs`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cleared {
    /// The bytes of the files deleted.
    pub bytes: u64,
    /// How many files could not be deleted (they stay).
    pub failed: usize,
}

/// Deletes exactly the files of `plan`; a file that cannot be deleted is skipped and counted. Logs `logs cleared` with the bytes.
#[must_use]
pub fn clear_logs(plan: &ClearPlan) -> Cleared {
    let mut cleared = Cleared { bytes: 0, failed: 0 };
    for file in &plan.files {
        match fs::remove_file(&file.path) {
            Ok(()) => cleared.bytes += file.bytes,
            // Gone already: nothing to free and nothing wrong.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => cleared.failed += 1,
        }
    }
    tracing::info!(bytes = cleared.bytes, failed = cleared.failed, "logs cleared");
    cleared
}

#[cfg(test)]
mod tests {
    use std::{fs::OpenOptions, io::Write, time::Duration};

    use zip::ZipArchive;

    use super::*;

    /// A scratch folder of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-logs-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }

        fn put(&self, relative: &str, content: &[u8]) {
            let path = self.path(relative);
            fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
            fs::write(path, content).expect("a file");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The entry names of the zip at `path`, sorted.
    fn names(path: &Path) -> Vec<String> {
        let archive = ZipArchive::new(File::open(path).expect("the zip opens")).expect("a zip");
        let mut names: Vec<String> = archive
            .file_names()
            .filter_map(Result::ok)
            .map(std::borrow::Cow::into_owned)
            .collect();
        names.sort();
        names
    }

    fn read(path: &Path, name: &str) -> Vec<u8> {
        let mut archive = ZipArchive::new(File::open(path).expect("the zip opens")).expect("a zip");
        let mut entry = archive.by_name(name).expect("the entry is in the zip");
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).expect("the entry reads");
        bytes
    }

    fn stamp() -> LocalStamp {
        LocalStamp {
            year: 2026,
            month: 12,
            day: 9,
            hour: 7,
            minute: 5,
            second: 3,
        }
    }

    #[test]
    fn the_bundle_holds_the_log_and_setting_folders_without_objectionable_json() {
        let data = Scratch::new("bundle");
        data.put("Log/Service.2026-12-09.log", b"service line\n");
        data.put("Log/Portal.2026-12-09.log", b"portal line\n");
        data.put("Log/old.zip.tmp", b"a bundle on its way");
        data.put("Setting/Sucrose.json", b"{}");
        data.put("Setting/OBJECTIONABLE.json", b"secret");
        data.put("Setting/Nested/objectionable.JSON", b"secret");
        data.put("Setting/Nested/Other.json", b"[]");
        data.put("Library/Theme/SucroseInfo.json", b"{}");
        data.put("Cache/Store/Store.json", b"{}");
        let dest = data.path("out.zip");

        let outcome = write_bundle(&data.0, &dest);

        assert!(
            matches!(outcome, BundleOutcome::Written { bytes } if bytes > 0),
            "{outcome:?}"
        );
        assert_eq!(
            names(&dest),
            [
                "Log/Portal.2026-12-09.log",
                "Log/Service.2026-12-09.log",
                "Setting/Nested/Other.json",
                "Setting/Sucrose.json"
            ],
            "only the two folders, under their names, without Objectionable.json in any case or a .tmp file"
        );
        assert_eq!(read(&dest, "Log/Service.2026-12-09.log"), b"service line\n");
        assert!(!data.path("out.zip.tmp").exists(), "the temporary file is renamed away");
    }

    #[test]
    fn without_an_objectionable_json_the_bundle_is_the_same() {
        let data = Scratch::new("plain");
        data.put("Setting/Sucrose.json", b"{}");
        let dest = data.path("out.zip");

        assert!(matches!(write_bundle(&data.0, &dest), BundleOutcome::Written { .. }));

        assert_eq!(names(&dest), ["Setting/Sucrose.json"]);
    }

    #[test]
    fn an_empty_or_missing_log_folder_still_gives_a_bundle_of_the_settings() {
        for with_empty_folder in [false, true] {
            let data = Scratch::new(if with_empty_folder { "empty" } else { "missing" });
            data.put("Setting/Sucrose.json", b"{}");
            if with_empty_folder {
                fs::create_dir_all(data.path("Log")).expect("an empty log folder");
            }
            let dest = data.path("out.zip");

            let outcome = write_bundle(&data.0, &dest);

            assert!(matches!(outcome, BundleOutcome::Written { .. }), "{outcome:?}");
            assert_eq!(names(&dest), ["Setting/Sucrose.json"]);
        }
    }

    #[test]
    fn a_log_file_that_is_being_written_is_copied_as_far_as_it_is() {
        let data = Scratch::new("writing");
        data.put("Setting/Sucrose.json", b"{}");
        let log = data.path("Log/Service.2026-12-09.log");
        fs::create_dir_all(log.parent().expect("a parent")).expect("a folder");
        // The logger holds the file open for append and has written a line and half of the next.
        let mut writer = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .expect("the logger opens its file");
        writer.write_all(b"first line\nsecond li").expect("the logger writes");
        let dest = data.path("out.zip");

        let outcome = write_bundle(&data.0, &dest);
        writer.write_all(b"ne\n").expect("the logger keeps writing");

        assert!(matches!(outcome, BundleOutcome::Written { .. }), "{outcome:?}");
        assert_eq!(read(&dest, "Log/Service.2026-12-09.log"), b"first line\nsecond li");
    }

    #[test]
    fn a_bundle_to_a_folder_that_cannot_be_written_fails_with_access() {
        let data = Scratch::new("access");
        data.put("Setting/Sucrose.json", b"{}");

        // The folder of the destination does not exist.
        let missing = data.path("nowhere/out.zip");
        assert_eq!(
            write_bundle(&data.0, &missing),
            BundleOutcome::Failed(BundleFailure::Access)
        );
        assert!(!data.path("nowhere").exists());

        // The destination is a folder: the rename fails after the temporary file was written, and the temporary file goes.
        let folder = data.path("taken.zip");
        fs::create_dir_all(&folder).expect("a folder in the way");
        assert_eq!(
            write_bundle(&data.0, &folder),
            BundleOutcome::Failed(BundleFailure::Access)
        );
        assert!(!data.path("taken.zip.tmp").exists(), "a failed bundle leaves nothing");
        assert!(folder.is_dir(), "the folder in the way is untouched");
    }

    #[test]
    fn the_default_name_is_the_legacy_tray_name_in_local_time() {
        assert_eq!(default_bundle_name(stamp()), "sucrose_log_20261209_070503.zip");
    }

    #[test]
    fn the_save_dialog_is_asked_for_the_legacy_title_filter_and_name_and_a_cancel_does_nothing() {
        let mut asked = None;
        let chosen = choose_destination(
            |request| {
                asked = Some(request.clone());
                Some(PathBuf::from("chosen.zip"))
            },
            stamp(),
        );

        assert_eq!(chosen, Some(PathBuf::from("chosen.zip")));
        assert_eq!(
            asked,
            Some(SaveRequest {
                title: "Save Log File".to_owned(),
                filter: "ZIP Files (*.zip)|*.zip|All Files (*.*)|*.*".to_owned(),
                default_name: "sucrose_log_20261209_070503.zip".to_owned(),
            })
        );
        assert_eq!(
            choose_destination(|_| None, stamp()),
            None,
            "a cancelled dialog gives no destination"
        );
    }

    #[test]
    fn the_utc_date_names_the_daily_log_files() {
        assert_eq!(utc_date(UNIX_EPOCH), "1970-01-01");
        assert_eq!(
            utc_date(UNIX_EPOCH + Duration::from_secs(951_782_400 + 86_399)),
            "2000-02-29"
        );
        assert_eq!(utc_date(UNIX_EPOCH + Duration::from_secs(1_796_689_920)), "2026-12-08");
    }

    #[test]
    fn the_running_processes_files_are_named_like_the_daily_appender_names_them() {
        assert_eq!(current_run_files("2026-12-09", false, &[]), ["Service.2026-12-09.log"]);
        assert_eq!(
            current_run_files("2026-12-09", true, &[2, 0, 2]),
            [
                "Service.2026-12-09.log",
                "Portal.2026-12-09.log",
                "Renderer-0.2026-12-09.log",
                "Renderer-2.2026-12-09.log"
            ]
        );
    }

    #[test]
    fn clear_logs_keeps_the_files_of_the_running_processes_and_the_plan_size_equals_the_freed_size() {
        let data = Scratch::new("clear");
        data.put("Log/Service.2026-12-09.log", b"today service");
        data.put("Log/Portal.2026-12-09.log", b"today portal that is not connected");
        data.put("Log/Renderer-0.2026-12-09.log", b"today renderer 0");
        data.put("Log/Renderer-1.2026-12-09.log", b"today renderer 1 that ended");
        data.put("Log/Service.2026-12-08.log", b"yesterday service");
        data.put("Log/Portal.2026-12-08.log", b"yesterday portal");
        data.put("Log/odd.tmp", b"stray");
        data.put("Log/Nested/Keep.log", b"inside a folder");
        let keep = current_run_files("2026-12-09", false, &[0]);

        let plan = clear_plan(&data.path("Log"), &keep);

        let planned: Vec<String> = plan
            .files
            .iter()
            .map(|file| file.path.file_name().expect("a name").to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            planned,
            [
                "Portal.2026-12-08.log",
                "Portal.2026-12-09.log",
                "Renderer-1.2026-12-09.log",
                "Service.2026-12-08.log",
                "odd.tmp"
            ]
        );
        let expected: u64 = [
            "yesterday portal",
            "today portal that is not connected",
            "today renderer 1 that ended",
            "yesterday service",
            "stray",
        ]
        .iter()
        .map(|text| text.len() as u64)
        .sum();
        assert_eq!(plan.bytes, expected);

        let cleared = clear_logs(&plan);

        assert_eq!(
            cleared,
            Cleared {
                bytes: plan.bytes,
                failed: 0
            },
            "the freed size is the size the plan showed"
        );
        assert!(data.path("Log/Service.2026-12-09.log").exists());
        assert!(data.path("Log/Renderer-0.2026-12-09.log").exists());
        assert!(data.path("Log/Nested/Keep.log").exists(), "a folder is not a log file");
        assert!(!data.path("Log/Portal.2026-12-08.log").exists());
        assert_eq!(
            clear_plan(&data.path("Log"), &keep).files.len(),
            0,
            "nothing is left to clear"
        );
    }

    #[test]
    fn a_missing_log_folder_has_an_empty_plan() {
        let data = Scratch::new("nolog");

        assert_eq!(clear_plan(&data.path("Log"), &[]), ClearPlan::default());
    }
}
